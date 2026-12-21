// The only host ABI: byte-oriented OS I/O and argv. No language-value services.
import fs from "node:fs";
import { constants as C } from "node:fs";
import { pathToFileURL } from "node:url";

export async function run(moduleBytes,args,options={}) {
  let memory;
  const opened=new Map();
  let next=3;
  const exit={status:0};
  const buffer=()=>new Uint8Array(memory.buffer);
  function slice(p,n) {
    if (p<0 || n<0 || p+n>memory.buffer.byteLength) throw new RangeError("invalid guest buffer");
    return buffer().subarray(p,p+n);
  }
  const syscall=(nr,a,b,c)=>{
    if(nr===1){exit.status=a;throw exit;}
    try {
      if(nr===3 || nr===4){
        const fd=a<3 ? a : opened.get(a);
        if(fd===undefined || (nr===3 && a===1)||(nr===3 && a===2)||(nr===4 && a===0))return -9;
        if(nr===3)return fs.readSync(fd,slice(b,c),0,c,null);
        return fs.writeSync(fd,slice(b,c),0,c);
      }
      if(nr===5){
        const view=buffer();
        let end=a;
        while(end<view.length && end-a<=4095 && view[end]!==0)end++;
        if(end===view.length||end-a>4095||end===a)return -22;
        const path=new TextDecoder("utf-8",{fatal:true}).decode(slice(a,end-a));
        const flags=new Map([[0,C.O_RDONLY],[577,C.O_WRONLY|C.O_CREAT|C.O_TRUNC],[193,C.O_WRONLY|C.O_CREAT|C.O_EXCL]]);
        if(!flags.has(b))return -22;
        const fd=fs.openSync(path,flags.get(b),c);
        const guest=next++;opened.set(guest,fd);return guest;
      }
      if(nr===6){
        if(!opened.has(a))return -9;
        fs.closeSync(opened.get(a));opened.delete(a);return 0;
      }
      return -38;
    } catch(error){return error?.code==="EINTR" ? -4 : -5;}
  };
  const {instance}=await WebAssembly.instantiate(moduleBytes,{burhan:{syscall}});
  memory=instance.exports.memory;
  const argv=3145728;
  const view=new DataView(memory.buffer), bytes=new TextEncoder();
  let cursor=argv+4+4*args.length+4;
  view.setUint32(argv,args.length,true);
  for(let i=0;i<args.length;i++){
    const arg=bytes.encode(args[i]);
    if(cursor+arg.length+1>=4194304)throw new Error("argv too large");
    view.setUint32(argv+4+4*i,cursor,true);
    slice(cursor,arg.length).set(arg);cursor+=arg.length+1;
  }
  try{instance.exports.run(argv);return 0;}
  catch(error){if(error===exit)return exit.status;throw error;}
  finally{for(const fd of opened.values())fs.closeSync(fd);}
}
if(process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href){
  if(!process.argv[2]){console.error("Usage: node run.mjs program.wasm [args...]");process.exitCode=2;}
  else process.exitCode=await run(fs.readFileSync(process.argv[2]),process.argv.slice(2));
}
