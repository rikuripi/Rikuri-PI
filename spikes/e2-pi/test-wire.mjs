import assert from 'node:assert/strict';
import {mkdtemp, rm} from 'node:fs/promises';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import {operationFor, validateReply, fixtureRequest} from './wire-client.mjs';

test('only exact synthetic prompt/result shapes select operations', () => {
  assert.deepEqual(operationFor({messages:[{role:'user',content:'E2_CANARY'}]}), {operation:'tool',value:'e2-canary'});
  assert.deepEqual(operationFor({messages:[{role:'user',content:[{type:'text',text:'E2_CANCEL'}]}]}), {operation:'cancel',value:'e2-canary'});
  assert.deepEqual(operationFor({messages:[{role:'toolResult',toolName:'rikuri_e2',toolCallId:'e2-normal',isError:false,
    content:[{type:'text',text:'e2-result:e2-canary'}]}]}), {operation:'result',value:'e2-result:e2-canary'});
  assert.throws(() => operationFor({messages:[{role:'user',content:'different'}]}));
  assert.throws(() => operationFor({messages:[{role:'toolResult',toolName:'other',content:[]}]}));
  assert.throws(() => validateReply({kind:'tool',name:'bash'}, 'tool'));
  assert.throws(() => validateReply({kind:'text',text:'E2_RESULT_OK',extra:true}, 'result'));
});

test('real owned Unix socket roundtrip and malformed-response refusal', async () => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'e2js-'));
  const socketPath = path.join(dir, 's');
  let count = 0;
  const server = net.createServer(socket => {
    socket.once('data', data => {
      const request = JSON.parse(data.toString());
      assert.equal(request.task, 'fixture-task');
      assert.equal(request.run, 'fixture-run');
      count++;
      socket.end(count === 1 ? '{"kind":"text","text":"E2_RESULT_OK"}\n' : count === 2 ? '{"kind":false}\n' : '{"kind":false,"kind":"text","text":"E2_RESULT_OK"}\n');
    });
  });
  try {
    await new Promise(resolve => server.listen(socketPath, resolve));
    const options = {socketPath,task:'fixture-task',run:'fixture-run'};
    assert.deepEqual(await fixtureRequest('result','e2-result:e2-canary',options), {kind:'text',text:'E2_RESULT_OK'});
    await assert.rejects(fixtureRequest('result','e2-result:e2-canary',options));
    await assert.rejects(fixtureRequest('result','e2-result:e2-canary',options));
  } finally {
    await new Promise(resolve => server.close(resolve));
    await rm(dir, {recursive:true});
  }
});
