import assert from "node:assert/strict";
import { mock, test } from "node:test";
import {
  enableTimers, makeCtx, makePi, startExtension, startServer,
} from "./harness.mjs";

async function connected(server, options = {}) {
  const h = await startExtension({ server, ...options });
  const connection = await server.waitForConnection(1);
  await server.waitForFrame(connection, (frame) => frame.type === "hello");
  return { h, connection };
}

async function ready(server, options = {}) {
  const result = await connected(server, options);
  server.send(result.connection, { type: "ready" });
  await server.waitForFrame(result.connection, (frame) => frame.type === "state");
  return result;
}

async function deliver(server, connection, id, envelope) {
  server.send(connection, { type: "deliver", id, envelope });
  return server.waitForFrame(
    connection,
    (frame) => (frame.type === "ack" || frame.type === "nack") && frame.id === id,
  );
}

async function dropToLate({ server, h, connection }, id, envelope) {
  await deliver(server, connection, id, envelope);
  h.ctx.hasPending = true;
  await h.pi.emit("turn_start", {}, h.ctx);
  h.ctx.hasPending = false;
  const dropped = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.queue === 0,
  );
  await h.pi.emit("turn_end", {}, h.ctx);
  await dropped;
}

test("deliver is ignored when stored context is no longer main", async (t) => {
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());
  const before = connection.frames.length;
  h.ctx.agent.kind = "sub";
  const tool = h.pi.tools.find((candidate) => candidate.name === "list_agents");
  const barrierCall = tool.execute("sub-barrier", {});
  const mcpReq = await server.waitForNewFrame(connection, (frame) => frame.type === "mcp", before);
  server.send(connection, { type: "deliver", id: "sub1", envelope: "<a2amx-message>sub</a2amx-message>" });
  server.send(connection, { type: "mcp", response: { id: mcpReq.request.id, result: { content: [] } } });
  await barrierCall;
  h.ctx.agent.kind = "main";
  h.ctx.idle = false;
  const stateStart = connection.frames.length;
  const barrier = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.idle === false,
    stateStart,
  );
  await h.pi.emit("turn_start", {}, h.ctx);
  const frame = await barrier;
  assert.equal(frame.queue, 0);
  assert.equal(h.pi.calls.length, 0);
  assert.equal(
    connection.frames.slice(before).some((item) => item.type === "ack" || item.type === "nack"),
    false,
  );
});

test("deliver throw clears delivering flag and drops unmatched deferred texts", async (t) => {
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  const first = "<a2amx-message>dropped-on-throw</a2amx-message>";
  const originalSend = h.pi.sendUserMessage;
  h.pi.sendUserMessage = (text, options) => {
    h.pi.calls.push({ text, options });
    h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: text } }, h.ctx);
    throw new Error("boom");
  };
  const nack1 = await deliver(server, connection, "t1", first);
  assert.equal(nack1.type, "nack");
  assert.equal(nack1.reason, "boom");

  h.ctx.idle = false;
  const unforced = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.idle === false,
  );
  await h.pi.emit("turn_start", {}, h.ctx);
  assert.equal((await unforced).queue, 0);

  const afterThrowStart = connection.frames.length;
  h.pi.sendUserMessage = originalSend;
  await deliver(server, connection, "m1", first);
  await server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.queue === 1,
    afterThrowStart,
  );
  h.ctx.draft = "no-stale-deferred";
  const barrier = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.draft === true,
    afterThrowStart,
  );
  await h.pi.emit("agent_start", {}, h.ctx);
  await barrier;
  assert.equal(
    connection.frames.slice(afterThrowStart).some((frame) => frame.type === "receipt"),
    false,
  );
});

test("deliver throw drains deferred receipt matching queued head after nack", async (t) => {
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  const first = "<a2amx-message>head-before-throw</a2amx-message>";
  const headStart = connection.frames.length;
  await deliver(server, connection, "m1", first);
  await server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.queue === 1,
    headStart,
  );

  const drainStart = connection.frames.length;
  h.pi.sendUserMessage = (text, options) => {
    h.pi.calls.push({ text, options });
    h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: first } }, h.ctx);
    throw new Error("second-boom");
  };
  const nack2 = deliver(server, connection, "t2", "<a2amx-message>second</a2amx-message>");
  const receipt = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "receipt" && frame.id === "m1",
    drainStart,
  );
  const drainedState = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.queue === 0,
    drainStart,
  );
  const nack2Frame = await nack2;
  const receiptFrame = await receipt;
  const drainedStateFrame = await drainedState;
  assert.equal(nack2Frame.type, "nack");
  assert.ok(connection.frames.indexOf(nack2Frame) < connection.frames.indexOf(receiptFrame));
  assert.ok(connection.frames.indexOf(receiptFrame) < connection.frames.indexOf(drainedStateFrame));
});

test("deliver success orders queue, ack, forced report before clearing delivering, then drain", async (t) => {
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  const one = "<a2amx-message>one</a2amx-message>";
  await deliver(server, connection, "m1", one);
  h.ctx.hasPending = true;
  const pendingState = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.host_pending === true,
  );
  await h.pi.emit("turn_start", {}, h.ctx);
  await pendingState;
  h.ctx.hasPending = false;

  const start = connection.frames.length;
  h.pi.sendUserMessage = (text, options) => {
    h.pi.calls.push({ text, options });
    h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: one } }, h.ctx);
  };
  const ackPromise = deliver(server, connection, "m2", "<a2amx-message>two</a2amx-message>");
  const forcedStatePromise = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.queue === 2,
    start,
  );
  const receiptPromise = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "receipt" && frame.id === "m1",
    start,
  );
  const drainedStatePromise = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.queue === 1,
    start,
  );

  const ackFrame = await ackPromise;
  const forcedStateFrame = await forcedStatePromise;
  const receiptFrame = await receiptPromise;
  const drainedStateFrame = await drainedStatePromise;
  assert.ok(connection.frames.indexOf(ackFrame) < connection.frames.indexOf(forcedStateFrame));
  assert.ok(connection.frames.indexOf(forcedStateFrame) < connection.frames.indexOf(receiptFrame));
  assert.ok(connection.frames.indexOf(receiptFrame) < connection.frames.indexOf(drainedStateFrame));
});

test("late entry is taken during delivery and prefers the first still-valid match", async (t) => {
  enableTimers(mock);
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  const same = "<a2amx-message>same</a2amx-message>";
  await dropToLate({ server, h, connection }, "m1", same);
  mock.timers.setTime(Date.now() + 1000);
  await dropToLate({ server, h, connection }, "m2", same);

  const start = connection.frames.length;
  h.pi.sendUserMessage = (text, options) => {
    h.pi.calls.push({ text, options });
    h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: same } }, h.ctx);
  };
  const firstLate = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "receipt" && frame.id === "m1",
    start,
  );
  const ack = deliver(server, connection, "m3", "<a2amx-message>other</a2amx-message>");
  await firstLate;
  await ack;

  const secondStart = connection.frames.length;
  const secondLate = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "receipt" && frame.id === "m2",
    secondStart,
  );
  await h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: same } }, h.ctx);
  await secondLate;
});

test("message_end matching both head and late entry resolves to head", async (t) => {
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  const dup = "<a2amx-message>dup</a2amx-message>";
  await dropToLate({ server, h, connection }, "late-dup", dup);
  const headStart = connection.frames.length;
  await deliver(server, connection, "head-dup", dup);
  await server.waitForNewFrame(connection, (frame) => frame.type === "state" && frame.queue === 1, headStart);

  const start = connection.frames.length;
  const headReceipt = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "receipt" && frame.id === "head-dup",
    start,
  );
  await h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: dup } }, h.ctx);
  await headReceipt;
  assert.equal(
    connection.frames.slice(start).some((frame) => frame.type === "receipt" && frame.id === "late-dup"),
    false,
  );
});

test("unforced report is suppressed during delivery", async (t) => {
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  const start = connection.frames.length;
  h.pi.sendUserMessage = (text, options) => {
    h.pi.calls.push({ text, options });
    h.ctx.idle = false;
    h.pi.emit("turn_start", {}, h.ctx);
  };
  const ack = await deliver(server, connection, "m1", "<a2amx-message>one</a2amx-message>");
  const state = await server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.queue === 1 && frame.idle === false,
    start,
  );
  assert.equal(
    connection.frames.slice(start, connection.frames.indexOf(ack)).some((frame) => frame.type === "state"),
    false,
  );
  assert.ok(connection.frames.indexOf(ack) < connection.frames.indexOf(state));
});

test("only current head is marked sawPending, including on forced report during delivery", async (t) => {
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  const one = "<a2amx-message>one</a2amx-message>";
  const two = "<a2amx-message>two</a2amx-message>";
  await deliver(server, connection, "m1", one);
  await deliver(server, connection, "m2", two);
  h.ctx.hasPending = true;
  const pendingState = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.host_pending === true,
  );
  await h.pi.emit("turn_start", {}, h.ctx);
  await pendingState;
  h.ctx.hasPending = false;
  const dropOne = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.queue === 1,
  );
  await h.pi.emit("turn_end", {}, h.ctx);
  await dropOne;
  h.ctx.draft = "check-m2";
  const checkTwo = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.draft === true,
  );
  await h.pi.emit("agent_start", {}, h.ctx);
  assert.equal((await checkTwo).queue, 1);

  const clearStart = connection.frames.length;
  const cleared = server.waitForNewFrame(connection, (frame) => frame.type === "state" && frame.queue === 0, clearStart);
  await h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: two } }, h.ctx);
  await cleared;

  h.ctx.hasPending = true;
  const m3Start = connection.frames.length;
  await deliver(server, connection, "m3", "<a2amx-message>three</a2amx-message>");
  await server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.queue === 1 && frame.host_pending === true,
    m3Start,
  );
  h.ctx.hasPending = false;
  const dropThree = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.queue === 0,
  );
  await h.pi.emit("turn_end", {}, h.ctx);
  await dropThree;
});

test("queue expiry uses strict greater-than at 120000ms", async (t) => {
  enableTimers(mock);
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  const deliveredAt = Date.now();
  const dStart = connection.frames.length;
  await deliver(server, connection, "m1", "<a2amx-message>boundary</a2amx-message>");
  await server.waitForNewFrame(connection, (frame) => frame.type === "state" && frame.queue === 1, dStart);

  mock.timers.setTime(deliveredAt + 120000);
  h.ctx.idle = false;
  const atBoundary = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.idle === false,
  );
  await h.pi.emit("turn_start", {}, h.ctx);
  assert.equal((await atBoundary).queue, 1);

  mock.timers.setTime(deliveredAt + 120001);
  h.ctx.idle = true;
  const pastBoundary = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.idle === true,
  );
  await h.pi.emit("turn_end", {}, h.ctx);
  assert.equal((await pastBoundary).queue, 0);
});

test("late entry boundary uses strict less-than at 120000ms without firing poll timers", async (t) => {
  enableTimers(mock);
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  const one = "<a2amx-message>one</a2amx-message>";
  await dropToLate({ server, h, connection }, "m1", one);
  const droppedOne = Date.now();
  mock.timers.setTime(droppedOne + 119999);
  const lateOne = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "receipt" && frame.id === "m1",
  );
  await h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: one } }, h.ctx);
  await lateOne;

  const two = "<a2amx-message>two</a2amx-message>";
  await dropToLate({ server, h, connection }, "m2", two);
  const droppedTwo = Date.now();
  mock.timers.setTime(droppedTwo + 120000);
  const start = connection.frames.length;
  await h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: two } }, h.ctx);
  h.ctx.idle = false;
  const barrier = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.idle === false,
    start,
  );
  await h.pi.emit("turn_start", {}, h.ctx);
  await barrier;
  assert.equal(
    connection.frames.slice(start).some((frame) => frame.type === "receipt" && frame.id === "m2"),
    false,
  );
});

test("late entries are pruned on report attempt even when bridge is not ready", async (t) => {
  enableTimers(mock);
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  const one = "<a2amx-message>one</a2amx-message>";
  await dropToLate({ server, h, connection }, "m1", one);
  const droppedAt = Date.now();

  server.send(connection, { type: "refused", reason: "daemon said no" });
  await deliver(server, connection, "barrier-1", "barrier-1");

  mock.timers.setTime(droppedAt + 120000);
  await h.pi.emit("turn_start", {}, h.ctx);
  mock.timers.setTime(droppedAt + 1000);

  const start = connection.frames.length;
  await h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: one } }, h.ctx);
  await deliver(server, connection, "barrier-2", "barrier-2");
  assert.equal(
    connection.frames.slice(start).some((frame) => frame.type === "receipt" && frame.id === "m1"),
    false,
  );
});

test("refusal keeps late entries", async (t) => {
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());
  const kept = "<a2amx-message>kept</a2amx-message>";
  await dropToLate({ server, h, connection }, "ref-late", kept);
  server.send(connection, { type: "refused", reason: "daemon said no" });
  await deliver(server, connection, "barrier-ref", "barrier-ref");
  const refReceipt = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "receipt" && frame.id === "ref-late",
  );
  await h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: kept } }, h.ctx);
  await refReceipt;
});

test("main session_shutdown clears late entries", async (t) => {
  enableTimers(mock);
  const server = await startServer();
  const { h, connection } = await ready(server, { env: { FAKE_BRIDGE_IGNORE_STDIN_END: "1" } });
  t.after(async () => h.teardown());
  const shutLate = "<a2amx-message>shut-late</a2amx-message>";
  await dropToLate({ server, h, connection }, "shut-late", shutLate);
  await h.pi.emit("session_shutdown", {}, h.ctx);
  const shutStart = connection.frames.length;
  await h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: shutLate } }, h.ctx);
  // If shutdown kept late entries, sendReceipt would write to the ended stdin, triggering
  // recordBridgeError and killing the child before the 1000 ms shutdown timer fires.
  mock.timers.tick(999);
  assert.equal(connection.socket.destroyed, false);
  assert.equal(
    connection.frames.slice(shutStart).some((frame) => frame.type === "receipt" && frame.id === "shut-late"),
    false,
  );
  mock.timers.tick(1);
  await h.waitForBridgeExit(1);
});

test("bridge close clears late entries and FIFO queue survives respawn", async (t) => {
  enableTimers(mock);
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());
  const closeLate = "<a2amx-message>close-late</a2amx-message>";
  const survived = "<a2amx-message>survived</a2amx-message>";
  await dropToLate({ server, h, connection }, "close-late", closeLate);
  const keepStart = connection.frames.length;
  await deliver(server, connection, "m-keep", survived);
  await server.waitForNewFrame(connection, (frame) => frame.type === "state" && frame.queue === 1, keepStart);
  server.close(connection);
  await h.waitForBridgeExit(1);
  mock.timers.tick(300);
  const connection2 = await server.waitForConnection(2);
  await server.waitForFrame(connection2, (frame) => frame.type === "hello");
  server.send(connection2, { type: "ready" });
  const initialState2 = await server.waitForFrame(connection2, (frame) => frame.type === "state");
  assert.equal(initialState2.queue, 1);
  const start2 = connection2.frames.length;
  await h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: closeLate } }, h.ctx);
  const keptReceipt = server.waitForNewFrame(
    connection2,
    (frame) => frame.type === "receipt" && frame.id === "m-keep",
    start2,
  );
  await h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: survived } }, h.ctx);
  await keptReceipt;
  assert.equal(
    connection2.frames.slice(start2).some((frame) => frame.type === "receipt" && frame.id === "close-late"),
    false,
  );
});

test("ready resets failed-start count and tool request ids continue across respawns", async (t) => {
  enableTimers(mock);
  const server = await startServer();
  const { h } = await connected(server);
  t.after(async () => h.teardown());

  const failCycle = async (fromConnection) => {
    for (let offset = 0; offset < 9; offset += 1) {
      const number = fromConnection + offset;
      server.close(server.connections[number - 1]);
      await h.waitForBridgeExit(number);
      mock.timers.tick(Math.min(300 * 2 ** offset, 5000));
      await server.waitForConnection(number + 1);
    }
  };

  await failCycle(1);
  const connection10 = server.connections[9];
  await server.waitForFrame(connection10, (frame) => frame.type === "hello");
  server.send(connection10, { type: "ready" });
  await server.waitForFrame(connection10, (frame) => frame.type === "state");

  const tool = h.pi.tools.find((candidate) => candidate.name === "list_agents");
  const call1 = tool.execute("c1", {});
  const req1 = await server.waitForFrame(connection10, (frame) => frame.type === "mcp");
  assert.equal(req1.request.id, 1);
  server.send(connection10, { type: "mcp", response: { id: 1, result: { content: [] } } });
  await call1;

  server.close(connection10);
  await h.waitForBridgeExit(10);
  mock.timers.tick(300);
  const connection11 = await server.waitForConnection(11);
  await server.waitForFrame(connection11, (frame) => frame.type === "hello");
  server.send(connection11, { type: "ready" });
  await server.waitForFrame(connection11, (frame) => frame.type === "state");

  const call2 = tool.execute("c2", {});
  const req2 = await server.waitForFrame(connection11, (frame) => frame.type === "mcp");
  assert.equal(req2.request.id, 2);
  server.send(connection11, { type: "mcp", response: { id: 2, result: { content: [] } } });
  await call2;

  await failCycle(11);
  assert.equal(
    h.ctx.notifications.some((notice) => notice.message.includes("cannot reach its daemon")),
    false,
  );
});

test("frame after invalid JSON in the same chunk is ignored", async (t) => {
  enableTimers(mock);
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  connection.socket.write("not-json\n");
  connection.socket.write(`${JSON.stringify({ type: "deliver", id: "stale", envelope: "<a2amx-message>stale</a2amx-message>" })}\n`);
  await h.waitForBridgeExit(1);
  assert.equal(h.pi.calls.length, 0);
  assert.equal(
    connection.frames.some((frame) => frame.type === "ack" || frame.type === "nack"),
    false,
  );
  mock.timers.tick(300);
  await server.waitForConnection(2);
});

test("second main session_start replaces context without respawning bridge", async (t) => {
  const server = await startServer();
  const ctx1 = makeCtx({ kind: "main", idle: true, draft: "" });
  const pi = makePi();
  const { h, connection } = await ready(server, { pi, ctx: ctx1 });
  t.after(async () => h.teardown());

  const ctx2 = makeCtx({ kind: "main", idle: false, draft: "second" });
  const registered = h.pi.tools.length;
  await h.pi.emit("session_start", {}, ctx2);
  assert.equal(h.pi.tools.length, registered);
  assert.equal(server.connections.length, 1);

  const state = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.idle === false && frame.draft === true,
  );
  await h.pi.emit("turn_start", {}, ctx1);
  await state;

  await deliver(server, connection, "m1", "<a2amx-message>second-ctx</a2amx-message>");
  assert.deepEqual(h.pi.calls.at(-1).options, { deliverAs: "aside", attribution: "agent" });
});

test("refusal stops the poll so a later ready starts a fresh interval phase", async (t) => {
  const realSetTimeout = globalThis.setTimeout;
  enableTimers(mock);
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  mock.timers.tick(300);
  server.send(connection, { type: "refused", reason: "daemon said no" });
  await deliver(server, connection, "barrier-ref", "barrier-ref");

  const reReadyStart = connection.frames.length;
  server.send(connection, { type: "ready" });
  await server.waitForNewFrame(connection, (frame) => frame.type === "state", reReadyStart);

  const phaseStart = connection.frames.length;
  h.ctx.draft = "phase-check";
  mock.timers.tick(200);
  await new Promise((resolve) => realSetTimeout(resolve, 100));
  assert.equal(
    connection.frames.slice(phaseStart).some((frame) => frame.type === "state" && frame.draft === true),
    false,
  );

  mock.timers.tick(300);
  await server.waitForFrame(
    connection,
    (frame) => frame.type === "state" && frame.draft === true,
    phaseStart,
    2000,
  );
});

test("stale heads drain one at a time so a deferred entry matching a later head still receipts", async (t) => {
  enableTimers(mock);
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  const e1 = "<a2amx-message>e1</a2amx-message>";
  const e2 = "<a2amx-message>e2</a2amx-message>";
  const originalSend = h.pi.sendUserMessage;
  await deliver(server, connection, "m1", e1);

  h.pi.sendUserMessage = (text, options) => {
    h.pi.calls.push({ text, options });
    h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: e1 } }, h.ctx);
    h.pi.emit("message_end", { message: { role: "user", attribution: "agent", content: e1 } }, h.ctx);
  };
  const m2Start = connection.frames.length;
  await deliver(server, connection, "m2", e2);
  await server.waitForNewFrame(connection, (frame) => frame.type === "receipt" && frame.id === "m1", m2Start);

  h.pi.sendUserMessage = originalSend;
  const m3Start = connection.frames.length;
  await deliver(server, connection, "m3", e1);
  await server.waitForNewFrame(connection, (frame) => frame.type === "state" && frame.queue === 2, m3Start);

  const expireStart = connection.frames.length;
  mock.timers.setTime(Date.now() + 120001);
  await h.pi.emit("turn_start", {}, h.ctx);
  await server.waitForFrame(
    connection,
    (frame) => frame.type === "receipt" && frame.id === "m3",
    expireStart,
    2000,
  );
});

test("deliver after refused sends no state frame", async (t) => {
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  server.send(connection, { type: "refused", reason: "daemon said no" });
  const afterRefusal = connection.frames.length;
  await deliver(server, connection, "r1", "<a2amx-message>r1</a2amx-message>");
  await deliver(server, connection, "r2", "<a2amx-message>r2</a2amx-message>");
  assert.equal(
    connection.frames.slice(afterRefusal).some((frame) => frame.type === "state"),
    false,
  );
});

test("tool call after refused throws not connected", async (t) => {
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  server.send(connection, { type: "refused", reason: "daemon said no" });
  await deliver(server, connection, "barrier-tool", "barrier-tool");
  const tool = h.pi.tools.find((candidate) => candidate.name === "list_agents");
  assert.throws(() => tool.execute("after-refused", {}), { message: "A2AMX is not connected" });
});

test("pending tool call rejects with connection lost on refused", async (t) => {
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  const tool = h.pi.tools.find((candidate) => candidate.name === "list_agents");
  const pending = tool.execute("pending-refused", {});
  let outcome = "pending";
  pending.then(
    () => { outcome = "resolved"; },
    (error) => { outcome = error.message; },
  );
  await server.waitForFrame(connection, (frame) => frame.type === "mcp");
  server.send(connection, { type: "refused", reason: "daemon said no" });
  await deliver(server, connection, "barrier-pending", "barrier-pending");
  assert.equal(outcome, "A2AMX connection lost");
});

test("session_shutdown is ignored when stored context is no longer main", async (t) => {
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  h.ctx.agent.kind = "sub";
  await h.pi.emit("session_shutdown", {}, h.ctx);
  h.ctx.agent.kind = "main";
  h.ctx.idle = false;
  const state = server.waitForNewFrame(
    connection,
    (frame) => frame.type === "state" && frame.idle === false,
  );
  await h.pi.emit("turn_start", {}, h.ctx);
  await state;
});

test("pending tool call rejects with connection lost when the bridge closes", async (t) => {
  const server = await startServer();
  const { h, connection } = await ready(server);
  t.after(async () => h.teardown());

  const tool = h.pi.tools.find((candidate) => candidate.name === "list_agents");
  const pending = tool.execute("pending-close", {});
  let outcome = "pending";
  pending.then(
    () => { outcome = "resolved"; },
    (error) => { outcome = error.message; },
  );
  await server.waitForFrame(connection, (frame) => frame.type === "mcp");
  server.close(connection);
  await server.waitForConnection(2);
  assert.equal(outcome, "A2AMX connection lost");
});
