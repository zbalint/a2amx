import assert from "node:assert/strict";
import net from "node:net";
import { test } from "node:test";
import { startServer } from "./harness.mjs";

test("a connection reset by the bridge side does not fail the run", { timeout: 60000 }, async (t) => {
  const server = await startServer();
  let client;
  t.after(async () => {
    client?.destroy();
    await server.shutdown();
  });

  client = net.createConnection({ host: "127.0.0.1", port: server.port });
  const connection = await server.waitForConnection(1);
  // Do not use events.once: it attaches an error listener that would mask the missing server handler.
  const closed = new Promise((resolve) => connection.socket.once("close", resolve));
  const frameRejected = assert.rejects(
    server.waitForFrame(connection, () => false, 0, 5000),
    /timed out waiting for bridge frame/,
  );

  client.resetAndDestroy();
  const hadError = await closed;
  assert.equal(hadError, true);
  await frameRejected;
});

test("a socket error other than a reset is thrown", { timeout: 30000 }, async (t) => {
  const server = await startServer();
  let client;
  t.after(async () => {
    client?.destroy();
    await server.shutdown();
  });

  client = net.createConnection({ host: "127.0.0.1", port: server.port });
  const connection = await server.waitForConnection(1);
  const error = Object.assign(new Error("broken pipe"), { code: "EPIPE" });
  assert.throws(() => connection.socket.emit("error", error), (thrown) => thrown === error);
});
