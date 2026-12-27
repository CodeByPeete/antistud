/* ---- LDraw: text -> geometry, everything the part refers to is generated here ---- */
const SW=16,ci=i=>{const a=(((i%SW)+SW)%SW)*2*Math.PI/SW;return[Math.cos(a),0,Math.sin(a)]},at=(p,y,s=1)=>[p[0]*s,y,p[2]*s];
const L=(t,c,...p)=>[t,c,...p.flat()],ref=(m,n,c=16)=>[1,c,...m,n];
const span=(n,f)=>Array.from({length:n},(_,i)=>f(i)).flat();
const kinds={
 edge:n=>span(n,i=>[L(2,24,ci(i),ci(i+1))]),
 disc:n=>span(n,i=>[L(3,16,[0,0,0],ci(i),ci(i+1))]),
 ndis:n=>span(n,i=>{const a=(i+.5)*2*Math.PI/SW,k=[Math.sign(Math.cos(a)),0,Math.sign(Math.sin(a))];return[L(3,16,ci(i+1),ci(i),k)]}),
 chrd:n=>span(Math.max(0,n-1),i=>[L(3,16,ci(0),ci(i+1),ci(i+2))]),
 cyli:n=>[...span(n,i=>[L(4,16,at(ci(i),1),at(ci(i+1),1),ci(i+1),ci(i))]),...span(n==SW?n:n+1,i=>[L(5,24,ci(i),at(ci(i),1),ci(i+1),ci(i-1))])],
 cylo:n=>span(n,i=>[L(4,16,at(ci(i),1),at(ci(i+1),1),ci(i+1),ci(i))]),
 con1:n=>[...span(n,i=>[L(4,16,at(ci(i),1),at(ci(i+1),1),at(ci(i+1),0,2),at(ci(i),0,2))]),...span(n==SW?n:n+1,i=>[L(5,24,at(ci(i),0,2),at(ci(i),1),at(ci(i+1),0,2),at(ci(i-1),0,2))])],
 ring2:n=>span(n,i=>[L(4,16,at(ci(i+1),0,3),at(ci(i+1),0,2),at(ci(i),0,2),at(ci(i),0,3))]),
};
const corner=(a,b,c,d)=>L(4,16,a,b,c,d),bx=[[-1,-1],[1,-1],[1,1],[-1,1]].map(([x,z])=>[x,z]);
const solids={
 rect:()=>[...span(4,i=>[L(2,24,at([bx[i][0],0,bx[i][1]],0),at([bx[(i+1)%4][0],0,bx[(i+1)%4][1]],0))]),corner([-1,0,-1],[1,0,-1],[1,0,1],[-1,0,1])],
 box5:()=>{const v=(i,y)=>[bx[i%4][0],y,bx[i%4][1]];return[...span(4,i=>[L(2,24,v(i,0),v(i+1,0)),L(2,24,v(i,1),v(i+1,1)),L(2,24,v(i,0),v(i,1)),corner(v(i,1),v(i+1,1),v(i+1,0),v(i,0))]),corner(v(3,1),v(2,1),v(1,1),v(0,1))]},
 stud:()=>[ref([0,0,0,6,0,0,0,1,0,0,0,6],'4-4edge'),ref([0,-4,0,6,0,0,0,1,0,0,0,6],'4-4edge'),ref([0,0,0,6,0,0,0,-4,0,0,0,6],'4-4cyli'),ref([0,-4,0,6,0,0,0,1,0,0,0,6],'4-4disc')],
 stud2:()=>[ref([0,0,0,4,0,0,0,1,0,0,0,4],'4-4edge'),ref([0,0,0,6,0,0,0,1,0,0,0,6],'4-4edge'),...solids.stud2a()],
 stud2a:()=>[ref([0,-4,0,4,0,0,0,1,0,0,0,4],'4-4edge'),ref([0,-4,0,6,0,0,0,1,0,0,0,6],'4-4edge'),'INV',ref([0,-4,0,4,0,0,0,4,0,0,0,4],'4-4cyli'),ref([0,-4,0,6,0,0,0,4,0,0,0,6],'4-4cyli'),ref([0,-4,0,2,0,0,0,1,0,0,0,2],'4-4ring2')],
};
const lib={};const file=n=>{n=n.toLowerCase().replace(/\.dat$/,'');if(!(n in lib)){const m=/^([1-4])-4(\w+)$/.exec(n);lib[n]=m&&kinds[m[2]]?kinds[m[2]](+m[1]*4):solids[n]?solids[n]():null}return lib[n]};
const NP={2:2,3:3,4:4,5:4};
const parse=s=>{const w=s.trim().split(/\s+/),t=+w[0];if(!w[0])return null;if(t==0)return /BFC\s+INVERTNEXT/.test(s)?'INV':null;if(t==1&&w.length>=15)return[1,w[1],...w.slice(2,14).map(Number),w.slice(14).join(' ')];if(NP[t]&&w.length>=2+NP[t]*3){const n=w.slice(2,2+NP[t]*3).map(Number);if(n.every(isFinite))return[t,w[1],...n]}return null};
const mul=(M,p)=>[M[0]+M[3]*p[0]+M[4]*p[1]+M[5]*p[2],M[1]+M[6]*p[0]+M[7]*p[1]+M[8]*p[2],M[2]+M[9]*p[0]+M[10]*p[1]+M[11]*p[2]];
const comp=(A,B)=>{const o=mul(A,B),r=[...o];for(let i=0;i<3;i++)for(let j=0;j<3;j++)r[3+i*3+j]=A[3+i*3]*B[3+j]+A[4+i*3]*B[6+j]+A[5+i*3]*B[9+j];return r};
const det=M=>M[3]*(M[7]*M[11]-M[8]*M[10])-M[4]*(M[6]*M[11]-M[8]*M[9])+M[5]*(M[6]*M[10]-M[7]*M[9]);
const I=[0,0,0,1,0,0,0,1,0,0,0,1],sub=(a,b)=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]],dot=(a,b)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2],cross=(a,b)=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]],len=a=>Math.hypot(...a),norm=a=>{const l=len(a)||1;return[a[0]/l,a[1]/l,a[2]/l]};
const pts=l=>span(NP[l[0]],i=>[[l[2+i*3],l[3+i*3],l[4+i*3]]]),key=p=>p.map(v=>Math.round(v*1000)).join();
function flat(rows){const o={f:[],e:[],c:[]};const go=(l,M,inv,id,c16,c24,top)=>{const c=l[1]==16?c16:l[1]==24?c24:l[1];if(l[0]==1){const k=file(l[14]);if(!k)return;let n=false;const m=comp(M,l.slice(2,14));if(det(l.slice(2,14))<0)inv=!inv;for(const x of k){if(x=='INV'){n=true;continue}go(x,m,inv!=n,id,c,l[1]==16?c24:24,false);n=false}return}
 const p=pts(l).map(x=>mul(M,x));if(l[0]==2)o.e.push({p,id,c,top});else if(l[0]==5)o.c.push({p,id,c,top});else{if(inv)p.reverse();o.f.push({p,id,c,top,n:norm(cross(sub(p[1],p[0]),sub(p[2],p[0])))})}};
 let n=false;for(const{id,s}of rows){const l=parse(s);if(l=='INV'){n=true;continue}if(l){go(l,I,n,id,16,24,true);n=false}}return o}
const tris=f=>f.p.length==3?[f.p]:[[f.p[0],f.p[1],f.p[2]],[f.p[0],f.p[2],f.p[3]]];
/* faces that meet in an edge */
function hinges(F){const m=new Map;for(const f of F)f.p.forEach((a,i)=>{const b=f.p[(i+1)%f.p.length],ka=key(a),kb=key(b);if(ka==kb)return;const k=ka<kb?ka+'|'+kb:kb+'|'+ka;let h=m.get(k);if(!h)m.set(k,h={a,b,f:[],o:[]});h.f.push(f);h.o.push(f.p[(i+2)%f.p.length])});return m}
const bend=h=>h.f.length<2?null:Math.acos(Math.max(-1,Math.min(1,dot(h.f[0].n,h.f[1].n))))*180/Math.PI;
function missing(F,limit,open,mine){const have=new Set;for(const e of[...F.e,...F.c]){const a=key(e.p[0]),b=key(e.p[1]);have.add(a<b?a+'|'+b:b+'|'+a)}const o=[];for(const[k,h]of hinges(F.f)){if(have.has(k)||!h.f.some(mine))continue;const w=bend(h);if(w==null){if(open)o.push([2,24,...h.a,...h.b])}else if(w>=limit)o.push([2,24,...h.a,...h.b]);else if(w>1)o.push([5,24,...h.a,...h.b,...h.o[0],...h.o[1]])}return o}
const num=v=>{const r=Math.round(v*1e4)/1e4;return String(r==0?0:r)},txt=l=>l.map((v,i)=>i>1&&typeof v=='number'?num(v):v).join(' ');
