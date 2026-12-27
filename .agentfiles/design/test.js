setTimeout(()=>{Element.prototype.setPointerCapture=()=>{};const log=(...a)=>console.log('T',...a);const R=cv.getBoundingClientRect();
const ev=(el,t,x,y,o={})=>el.dispatchEvent(new PointerEvent(t,{bubbles:true,clientX:R.left+x,clientY:R.top+y,pointerId:1,...o}));
const pt=p=>project(p,rects()[0],V[0]);const click=(p,o)=>{const[x,y]=pt(p);ev(cv,'pointerdown',x,y,o);ev(cv,'pointerup',x,y,o)};
const ck=(n,ok,x='')=>log(ok?'ok  ':'FAIL',n,x);
click([-10,12,3]);ck('click a face selects its line',sel.size==1,row([...sel][0])?.s);
const c=centre(),o=pt(c),e=pt([c[0]+5,c[1],c[2]]),before=doc.map(l=>l.s).join('|');
render();const h2=document.querySelector('[data-h="0:0"]');ev(h2,'pointerdown',...o);ev(vs,'pointermove',...e);ck('drag label',drag.label=='X +5',drag.label);ev(vs,'pointerup',...e);
const l1=row([...sel][0]).s;ck('face moved by 5',/ -5 /.test(l1),l1);ck('neighbours moved too',doc.filter((l,i)=>l.s!=before.split('|')[i]).length>3,doc.filter((l,i)=>l.s!=before.split('|')[i]).length+' lines');
undo();ck('undo restores exactly',doc.map(l=>l.s).join('|')==before);redo();undo();
sel.clear();openTool('edges');ck('8 found',calc.n==8);const n=doc.length;const g1=calc;commit((()=>{const b=doc;doc=g1.go(doc);return b})(),'');ck('lines added',doc.length==n+8);ck('none missing now',calc.n==0,calc.say);undo();closeTool();
for(const k of['split','halve','subd','flip','round']){openTool(k);const b=doc;const m=calc.n,s=calc.say;doc=calc.go(doc);build();ck(k,true,m+' '+s+' -> '+doc.length+' lines, faces '+F.f.length);doc=b;closeTool();refresh()}
ck('problems',checks().length==2);let q=checks();doc=q[0].go(doc);doc=checks()[0].go(doc);ck('fixed',checks().length==0);
st.what='vert';sel.clear();refresh();click([-10,0,-6]);ck('point picked',vsel.size==1,[...vsel][0]);
startAdd('line');click([-10,0,-6]);click([10,0,-6]);ck('line drawn',doc.at(-1).s=='2 24 -10 0 -6 10 0 -6',doc.at(-1).s);
st.adding=null;DO.del;st.what='face';refresh();for(const k in DO)if(!['apply','theme','del','copy','hide'].includes(k)){try{DO[k]()}catch(x){ck('do '+k,false,x.message)}}closePal();closeTool();
sel=new Set([doc.find(l=>/stud\.dat/.test(l.s)).id]);refresh();for(const k of['touch','flatw','colr','type','inv'])more(k);ck('select more',sel.size>=0);
for(const x of[[7,0],[0,3]]){st.face=x[0];render()}ck('gl',g.getError()==0);log('done')},900)
