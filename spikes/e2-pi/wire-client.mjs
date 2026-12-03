// First-party synthetic route; no HTTP, provider credentials or fallback.
import net from 'node:net';

function text(content) {
  if (typeof content === 'string') return content;
  if (!Array.isArray(content) || content.some(c => c.type !== 'text' || typeof c.text !== 'string')) throw Error('fixture content refused');
  return content.map(c => c.text).join('');
}
export function operationFor(context) {
  const last = context.messages?.at(-1);
  if (!last) throw Error('missing fixture input');
  const value = text(last.content);
  if (last.role === 'user' && value === 'E2_CANARY') return {operation:'tool',value:'e2-canary'};
  if (last.role === 'user' && value === 'E2_CANCEL') return {operation:'cancel',value:'e2-canary'};
  if (last.role === 'toolResult' && last.toolName === 'rikuri_e2' && last.toolCallId === 'e2-normal'
      && last.isError === false && value === 'e2-result:e2-canary') return {operation:'result',value};
  throw Error('unexpected fixture context');
}
export function validateReply(value, operation) {
  const expected = operation === 'result' ? {kind:'text',text:'E2_RESULT_OK'} : operation === 'cancel_seen' ? {kind:'ack'} :
    {kind:'tool',id:operation === 'tool' ? 'e2-normal':'e2-cancel',name:'rikuri_e2',
      arguments:{mode:operation === 'tool' ? 'normal':'block',value:'e2-canary'}};
  function equal(a,b) {
    if (a === b) return true;
    if (!a || !b || typeof a !== 'object' || typeof b !== 'object' || Array.isArray(a) || Array.isArray(b)) return false;
    return Object.keys(a).length === Object.keys(b).length && Object.keys(b).every(k => Object.hasOwn(a,k) && equal(a[k],b[k]));
  }
  if (!['tool','result','cancel','cancel_seen'].includes(operation) || !equal(value,expected)) throw Error('model reply refused');
  return value;
}
export function fixtureRequest(operation,value, options = {}) {
  const socketPath = options.socketPath ?? '/model.sock';
  const task = options.task ?? process.env.E2_TASK_ID;
  const run = options.run ?? process.env.E2_RUN_ID;
  return new Promise((resolve,reject) => {
    const socket = net.createConnection(socketPath);
    let data = Buffer.alloc(0), done = false;
    const finish = (error,result) => {
      if (done) return;
      done = true; clearTimeout(timer); socket.destroy();
      error ? reject(error) : resolve(result);
    };
    const timer = setTimeout(() => finish(Error('fixture socket deadline exceeded')),3000);
    socket.on('connect', () => socket.end(JSON.stringify({task,run,operation,value})+'\n'));
    socket.on('error', error => finish(error));
    socket.on('data', chunk => {
      data = Buffer.concat([data,chunk]);
      if (data.length > 4096) return finish(Error('model byte budget exceeded'));
      if (!data.includes(10)) return;
      try {
        if (data.at(-1) !== 10 || data.subarray(0,-1).includes(10)) throw Error('model framing refused');
        const value = JSON.parse(data.toString('utf8'));
        if (data.toString('utf8') !== JSON.stringify(value)+'\n') throw Error('noncanonical or duplicate model data');
        finish(null,validateReply(value,operation));
      } catch (error) { finish(error); }
    });
    socket.on('end', () => { if (!done) finish(Error('truncated model reply')); });
  });
}
