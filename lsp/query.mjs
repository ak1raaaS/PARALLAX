import {spawn} from "node:child_process";
import {resolve} from "node:path";
import {pathToFileURL} from "node:url";
import {readFileSync} from "node:fs";
const {text,languageId,line,name}=JSON.parse(readFileSync(0,'utf8'));
const server=spawn(process.execPath,[resolve('node_modules/typescript-language-server/lib/cli.mjs'),'--stdio'],{windowsHide:true,stdio:['pipe','pipe','inherit']});
let buf=Buffer.alloc(0),seq=0;
const pending=new Map();
function send(data){
const msg=Buffer.from(JSON.stringify({jsonrpc:'2.0',...data}));
server.stdin.write('Content-Length: '+msg.length+'\r\n\r\n');server.stdin.write(msg);
}
function request(method,params){
return new Promise(done=>{pending.set(++seq,done);send({id:seq,method,params})})
}
server.stdout.on('data',data=>{
buf=Buffer.concat([buf,data]);
while(true){
const i=buf.indexOf('\r\n\r\n');if(i<0)return;
const size=Number(/Content-Length:\s*(\d+)/i.exec(buf.subarray(0,i).toString())[1]);
if(buf.length<i+4+size)return;
const msg=JSON.parse(buf.subarray(i+4,i+4+size));buf=buf.subarray(i+4+size);
if(msg.method&&msg.id!=null)send({id:msg.id,result:null});
else if(pending.has(msg.id)){pending.get(msg.id)(msg.result);pending.delete(msg.id)}
}});
const timer=setTimeout(()=>{server.kill();process.exit(2)},25000);
try{
const uri=pathToFileURL(resolve('unsaved.'+({typescript:'ts',typescriptreact:'tsx',javascript:'js',javascriptreact:'jsx'})[languageId])).href;
const pos=text.split('\n')[line].indexOf(name);
if(pos<0)throw Error('Select a named declaration');
const params={textDocument:{uri},position:{line,character:pos}};
await request('initialize',{processId:process.pid,rootUri:pathToFileURL(resolve('.')).href,capabilities:{textDocument:{callHierarchy:{},hover:{contentFormat:['plaintext']}}},initializationOptions:{disableAutomaticTypingAcquisition:true,tsserver:{path:resolve('node_modules/typescript/lib/tsserver.js')}}});
send({method:'initialized',params:{}});
send({method:'textDocument/didOpen',params:{textDocument:{uri,languageId,version:1,text}}});
const result={};
for(const m of ['definition','hover','references','typeDefinition','prepareCallHierarchy']){
const value=await request('textDocument/'+m,{...params,context:{includeDeclaration:false}});
if(value&&(!Array.isArray(value)||value.length))result[m]=value;
}
for(const item of result.prepareCallHierarchy||[]){
for(const m of ['incomingCalls','outgoingCalls']){
const calls=await request('callHierarchy/'+m,{item});if(calls)result[m]=calls;
}}
console.log(JSON.stringify(result,null,2));
await request('shutdown',null);send({method:'exit'});
}finally{clearTimeout(timer);server.stdin.end();server.kill()}
