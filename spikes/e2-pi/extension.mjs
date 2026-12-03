// Loaded only by the pinned Pi INSIDE the admitted envelope, never by local tests.
import {createProvider, createAssistantMessageEventStream, Type} from '@earendil-works/pi-ai';
import {fixtureRequest, operationFor} from './wire-client.mjs';

const providerId = 'rikuri-fixture';
const apiId = 'rikuri-fixture';
const modelId = 'fixture';
function streamFixture(model, context) {
  const stream = createAssistantMessageEventStream();
  (async () => {
    let message = {role:'assistant',api:apiId,provider:providerId,model:modelId,content:[],timestamp:Date.now(),
      stopReason:'stop',usage:{input:0,output:0,cacheRead:0,cacheWrite:0,totalTokens:0,
        cost:{input:0,output:0,cacheRead:0,cacheWrite:0,total:0}}};
    try {
      const {operation,value} = operationFor(context);
      const reply = await fixtureRequest(operation,value);
      stream.push({type:'start',partial:{...message}});
      if (reply.kind === 'tool') {
        const block = {type:'toolCall',id:reply.id,name:reply.name,arguments:reply.arguments};
        message = {...message,content:[block],stopReason:'toolUse'};
        stream.push({type:'toolcall_start',contentIndex:0,partial:{...message}});
        stream.push({type:'toolcall_end',contentIndex:0,toolCall:block,partial:{...message}});
      } else {
        message = {...message,content:[{type:'text',text:reply.text}]};
        stream.push({type:'text_start',contentIndex:0,partial:{...message}});
        stream.push({type:'text_delta',contentIndex:0,delta:reply.text,partial:{...message}});
        stream.push({type:'text_end',contentIndex:0,content:reply.text,partial:{...message}});
      }
      stream.push({type:'done',reason:message.stopReason,message}); stream.end(message);
    } catch (error) {
      message = {...message,stopReason:'error',errorMessage:String(error)};
      stream.push({type:'error',reason:'error',error:message}); stream.end(message);
    }
  })();
  return stream;
}
export default function register(pi) {
  pi.registerProvider(createProvider({id:providerId,
    auth:{apiKey:{id:'fixture',name:'Credential-free fixture',resolve:async () => ({auth:{}})}},
    models:[{id:modelId,name:'Controller-owned fixture',api:apiId,provider:providerId,baseUrl:'http://fixture.invalid',
      reasoning:false,input:['text'],contextWindow:32768,maxTokens:1024,cost:{input:0,output:0,cacheRead:0,cacheWrite:0}}],
    api:{stream:streamFixture,streamSimple:streamFixture}}));
  pi.registerTool({name:'rikuri_e2',label:'Rikuri E2 fixture',description:'Bounded synthetic canary or cancellable wait',
    parameters:Type.Object({mode:Type.Union([Type.Literal('normal'),Type.Literal('block')]),value:Type.Literal('e2-canary')}),
    async execute(id, args, signal) {
      if (args.value !== 'e2-canary' || !['normal','block'].includes(args.mode)) throw Error('fixture tool input refused');
      if (args.mode === 'normal') return {content:[{type:'text',text:'e2-result:e2-canary'}],details:{fixture:true}};
      await new Promise((resolve,reject) => {
        const timer = setTimeout(() => {
          signal?.removeEventListener('abort',aborted); reject(Error('cancel signal deadline exceeded'));
        },16000);
        const aborted = () => {
          clearTimeout(timer); signal?.removeEventListener('abort',aborted);
          fixtureRequest('cancel_seen','e2-canary').then(() => reject(Error('E2_CANCELLED')),reject);
        };
        if (!signal) { clearTimeout(timer); reject(Error('missing cancellation signal')); }
        else if (signal.aborted) aborted();
        else signal.addEventListener('abort',aborted,{once:true});
      });
      throw Error('blocked tool unexpectedly completed');
    }});
}
