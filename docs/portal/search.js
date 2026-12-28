'use strict';
const input=document.getElementById('search');
const items=Array.from(document.querySelectorAll('[data-entry]'));
const count=document.getElementById('count');
if(input&&count){input.addEventListener('input',()=>{const q=input.value.normalize('NFKC').trim().toLocaleLowerCase();let n=0;for(const item of items){const match=item.textContent.normalize('NFKC').toLocaleLowerCase().includes(q);item.hidden=!match;if(match)n++;}count.textContent=String(n)+' / '+String(items.length);});}
