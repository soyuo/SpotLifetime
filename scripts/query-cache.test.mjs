import assert from "node:assert/strict";
import test from "node:test";
import { createQueryClient, invalidateLocalData } from "../src/query-client.ts";

test("local analytics cache is reused and invalidated after data changes", async (t) => {
  const client = createQueryClient();
  const queryKey = ["advanced-analytics", "profile-a", "2024"];
  let requests = 0;
  const queryFn = async () => ++requests;

  assert.equal(await client.fetchQuery({ queryKey, queryFn }), 1);
  const cacheHitStarted = performance.now();
  assert.equal(await client.fetchQuery({ queryKey, queryFn }), 1);
  const cacheHitMs = performance.now() - cacheHitStarted;
  assert.ok(cacheHitMs < 500, `cached analytics query took ${cacheHitMs.toFixed(2)}ms`);
  t.diagnostic(`cached analytics query: ${cacheHitMs.toFixed(2)}ms`);
  assert.equal(requests, 1);

  await invalidateLocalData(client);

  assert.equal(await client.fetchQuery({ queryKey, queryFn }), 2);
  assert.equal(requests, 2);
  client.clear();
});
