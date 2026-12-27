// Deterministic synthetic source. Only stdin can advance a pending read.
// No HTTP control endpoint, file system input or external host.
import {WebSocketServer,WebSocket} from 'ws';
import {createInterface} from 'node:readline';
import {readFileSync} from 'node:fs';
import {randomUUID} from 'node:crypto';

const port=Number(process.argv[2]);
if(!Number.isInteger(port)||port<17323||port>17332)throw new Error('Use an isolated test port');
const session=randomUUID();
const fixtures=JSON.parse(readFileSync(new URL('../../shared/source-contract.json',import.meta.url)));
const item=fixtures.find(f=>f.name==='report-baseline').snapshot.activities[0];
const report=JSON.parse(readFileSync(new URL('../../shared/lab-fixtures.json',import.meta.url))).baseline;
const server=new WebSocketServer({host:'127.0.0.1',path:'/events',port});
let client,clientId,version=1,requests=[];
const log=(event)=>console.log(JSON.stringify({event}));
const send=value=>{
  if(client?.readyState===WebSocket.OPEN)client.send(JSON.stringify({...value,sourceSessionId:session}));
};
function activity(v=version){
  return {...item,version:v,syncedAt:Date.now(),sourceAt:Date.now()-900};
}
function snapshot(activities=[activity()]){
  send({type:'clinical:snapshot',settings:{privacy:false,role:'clinician',connectivity:'fresh',locked:false,fullscreen:false},activities});
}
server.on('listening',()=>log('listening'));
server.on('connection',socket=>{
  if(client){socket.terminate();return;}
  client=socket;
  send({type:'transport:hello',protocolVersion:2});
  socket.on('close',()=>{client=undefined;clientId=undefined;requests=[];});
  socket.on('message',data=>{
    const msg=JSON.parse(data.toString());
    if(msg.type==='transport:subscribe' && msg.role==='island' && msg.protocolVersion===2){
      clientId=msg.clientId;
      send({type:'transport:ready',role:'island',protocolVersion:2,clientId});
      return;
    }
    if(!clientId||msg.sourceSessionId!==session)throw new Error('Wrong client');
    switch(msg.type){
      case 'clinical:sync': snapshot();log('online');break;
      case 'clinical:lab-read':
        if(msg.reportId!==item.labRef.id||msg.version!==version||
          !Object.entries(item.identity).every(([k,v])=>msg.identity[k]===v))throw new Error('Stale request');
        requests.push(msg);
        log('read');
        break;
      case 'experiment:result': if(msg.status!=='applied')throw new Error('Timer action failed');log('timer');break;
      default: throw new Error('Unexpected command');
    }
  });
});
const input=createInterface({input:process.stdin});
input.on('line',action=>{
  switch(action){
    case 'timer':
      send({type:'experiment:action',targetClientId:clientId,requestId:randomUUID(),
            action:{kind:'personal',command:'start',duration:300000}});
      return;
    case 'publish':snapshot();break;
    case 'delete':snapshot([]);break;
    case 'revision':version++;snapshot();break;
    case 'privacy':send({type:'clinical:settings',settings:{privacy:true}});break;
    case 'lock':send({type:'clinical:settings',settings:{locked:true}});break;
    case 'role':send({type:'clinical:settings',settings:{role:'none'}});break;
    case 'withdraw':snapshot([{...activity(),withdrawn:true}]);break;
    case 'notice':send({type:'clinical:activity',activity:activity(++version)});break;
    case 'disconnect':client.terminate();break;
    case 'reply':
    case 'mismatch':{
      const pending=requests.shift();
      if(!pending)throw new Error('No request');
      send({type:'clinical:lab-report',requestId:pending.requestId,
        report:{...report,id:pending.reportId,version:pending.version+(action==='mismatch'?1:0),identity:pending.identity}});
      break;
    }
    default:throw new Error('Unknown test event');
  }
  log(action);
});
input.on('close',()=>{
  for(const socket of server.clients)socket.terminate();
  server.close();
});
