// Browser-only byte I/O adapter for the sovereign module. No parser, compiler,
// number operations, collections, or Burhan value protocol live in JS.
export async function runBrowser(moduleBytes,{args=[],input="",files=new Map()}={}){
  const enc=new TextEncoder(), dec=new TextDecoder("utf-8",{fatal:true});
  const virtual=new Map([...files].map(([k,v])=>[k,typeof v==="string"?enc.encode(v):new Uint8Array(v)]));
  const inBytes=typeof input==="string"?enc.encode(input):new Uint8Array(input);
  const reads=new Map([[0,{bytes:inBytes,offset:0}]]);
  const writes=new Map([[1,[]],[2,[]]]);
  const opened=new Map();
  let memory,next=3, total=0;
  const exit={status:0};
  const bytes=()=>new Uint8Array(memory.buffer);
  function slice(p,n){
    if(p<0||n<0||p+n>bytes().length)throw new RangeError("invalid buffer");
    return bytes().subarray(p,p+n);
  }
  function syscall(n,a,b,c){
    if(n===1){exit.status=a;throw exit;}
    try{
      if(n===3){
        const file=reads.get(a);if(!file)return -9;
        const part=file.bytes.subarray(file.offset,file.offset+c);
        slice(b,c).set(part);file.offset+=part.length;return part.length;
      }
      if(n===4){
        const parts=writes.get(a);if(!parts)return -9;
        if(c<0||total+c>16*1024*1024)return -5;
        total+=c;parts.push(slice(b,c).slice());return c;
      }
      if(n===5){
        let end=a;
        while(end<bytes().length&&end-a<=4095&&bytes()[end]!==0)end++;
        if(end===a||end-a>4095||end>=bytes().length)return -22;
        const path=dec.decode(slice(a,end-a));
        if(b===0){
          if(!virtual.has(path))return -2;
          const fd=next++;reads.set(fd,{bytes:virtual.get(path),offset:0});opened.set(fd,{path,write:false});return fd;
        }
        if(b!==193&&b!==577)return -22;
        if(b===193&&virtual.has(path))return -17;
        const fd=next++;virtual.set(path,new Uint8Array());writes.set(fd,[]);opened.set(fd,{path,write:true});return fd;
      }
      if(n===6){
        const file=opened.get(a);if(!file)return -9;
        if(file.write)virtual.set(file.path,join(writes.get(a)));
        opened.delete(a);reads.delete(a);writes.delete(a);return 0;
      }
      return -38;
    }catch{return -5;}
  }
  function join(parts){
    const result=new Uint8Array(parts.reduce((n,p)=>n+p.length,0));
    let i=0;for(const part of parts){result.set(part,i);i+=part.length;}
    return result;
  }
  const {instance}=await WebAssembly.instantiate(moduleBytes,{burhan:{syscall}});
  memory=instance.exports.memory;
  const base=3145728,view=new DataView(memory.buffer);
  const argv=["burhan.wasm",...args];
  let cursor=base+4+4*argv.length+4;
  view.setUint32(base,argv.length,true);
  for(let i=0;i<argv.length;i++){
    const value=enc.encode(argv[i]);
    if(cursor+value.length+1>=4194304)throw new RangeError("argv too large");
    view.setUint32(base+4+4*i,cursor,true);slice(cursor,value.length).set(value);cursor+=value.length+1;
  }
  try{instance.exports.run(base);}
  catch(error){if(error!==exit)throw error;}
  finally{for(const fd of [...opened.keys()])syscall(6,fd,0,0);}
  return {status:exit.status,stdout:dec.decode(join(writes.get(1))),stderr:dec.decode(join(writes.get(2))),files:virtual};
}
