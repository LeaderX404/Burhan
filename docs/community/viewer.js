"use strict";
(() => {
 const get=id=>document.getElementById(id), data=JSON.parse(get("cases").textContent);
 function index(hash){const m=/^#case=([1-3])$/.exec(hash);return m?Number(m[1])-1:0}
 function render(i){const r=data[i];get("case").value=String(i+1);get("source").textContent=r.source;get("stdout").textContent=r.stdout;get("digest").textContent=r.elf_sha256;get("source-link").href=r.source_file;get("stdout-link").href=r.output_file;const u=new URL(location.href);u.search="";u.hash="case="+(i+1);get("share-url").value=u.href;}
 get("case").addEventListener("change",()=>{const i=Number(get("case").value)-1;if(!Number.isInteger(i)||i<0||i>=data.length)return;location.hash="case="+(i+1);render(i)});
 window.addEventListener("hashchange",()=>render(index(location.hash)));
 get("copy").addEventListener("click",async()=>{const f=get("share-url");try{await navigator.clipboard.writeText(f.value);get("status").textContent="نُسخ الرابط."}catch{f.focus();f.select();get("status").textContent="انسخ الرابط المحدد."}});
 render(index(location.hash));
})();
