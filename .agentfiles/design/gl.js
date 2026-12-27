/* ---- drawing ---- */
const cv=document.querySelector('canvas.gl'),g=cv.getContext('webgl2',{antialias:true,alpha:true,premultipliedAlpha:true});
const prog=(v,f)=>{const p=g.createProgram();for(const[t,s]of[[g.VERTEX_SHADER,v],[g.FRAGMENT_SHADER,f]]){const h=g.createShader(t);g.shaderSource(h,'#version 300 es\nprecision highp float;precision highp int;'+s);g.compileShader(h);if(!g.getShaderParameter(h,g.COMPILE_STATUS))console.error(g.getShaderInfoLog(h));g.attachShader(p,h)}g.linkProgram(p);p.u=n=>p[n]??=g.getUniformLocation(p,n);return p};
const pT=prog(`in vec3 p,n,k0,k1,k2,k3;in float s;uniform mat4 m;uniform mat3 r;uniform int mode;out vec3 N,K;out float S;void main(){gl_Position=m*vec4(p,1);N=r*n;K=mode==1?k1:mode==5?k2:mode==6?k3:k0;S=s;}`,
`in vec3 N,K;in float S;uniform int mode;uniform vec3 hold;uniform float rear;out vec4 o;void main(){vec3 n=normalize(N);bool front=n.z<0.;if(mode==4&&!front)discard;if(!front)n=-n;vec3 c=K;if(mode==2)c=front?vec3(.0,.52,.17):vec3(.71,0,0);if(mode==3&&!front)c=vec3(.71,0,0);
float d=max(dot(n,normalize(vec3(-.42,.62,-.66))),0.),f=max(dot(n,normalize(vec3(.7,.1,-.5))),0.);float l=.62+.46*d+.22*f;vec3 h=normalize(normalize(vec3(-.42,.62,-.66))+vec3(0,0,-1));float sp=pow(max(dot(n,h),0.),36.)*.18;c=mix(c,vec3(1),.05)*l+sp;c=mix(c,hold*(.82+.2*d),S);o=vec4(c,1);}`);
const pL=prog(`in vec2 q;in vec3 a,b,c,d,k;uniform mat4 m;uniform vec2 v;uniform float t,z;uniform int cond;uniform float far;out float Fd;out vec3 K;void main(){vec4 A=m*vec4(a,1),B=m*vec4(b,1);vec2 e=(B.xy-A.xy)*v;float L=max(length(e),1e-5);vec2 n=vec2(-e.y,e.x)/L;if(cond==1){vec2 C=((m*vec4(c,1)).xy-A.xy)*v,E=((m*vec4(d,1)).xy-A.xy)*v;if(dot(C,n)*dot(E,n)<-1e-3){gl_Position=vec4(9,9,9,1);return;}}vec4 P=mix(A,B,q.x);P.xy+=(n*q.y+e/L*(q.x*2.-1.)*.8)*t/v;P.z-=z;K=k;Fd=far>0.?1.-smoothstep(far*.25,far,length(mix(a,b,q.x).xz)):1.;gl_Position=P;}`,`in vec3 K;in float Fd;uniform vec4 o1;out vec4 o;void main(){o=o1.a>0.?o1:vec4(K,1);o.a*=Fd;}`);
const pP=prog(`in vec3 p;in float s;uniform mat4 m;uniform float t;out float S;void main(){gl_Position=m*vec4(p,1);gl_Position.z-=.004;gl_PointSize=t*(1.+s*.5);S=s;}`,`in float S;uniform vec3 ink,hold;out vec4 o;void main(){float d=length(gl_PointCoord-.5)*2.;if(d>1.)discard;o=vec4(S>.5&&d<.62?hold:ink,1);}`);
const pS=prog(`in vec2 q;uniform mat4 m;uniform vec4 b;uniform float y;out vec2 P;void main(){P=vec2(q.x*2.-1.,q.y)*45.+b.xy;gl_Position=m*vec4(P.x,y,P.y,1);}`,`in vec2 P;uniform vec4 b;uniform float a;out vec4 o;void main(){vec2 d=max(abs(P-b.xy)-b.zw+2.,0.);float s=exp(-dot(d,d)/42.);o=vec4(0,0,0,s*a);}`);
const buf=a=>{const b=g.createBuffer();g.bindBuffer(g.ARRAY_BUFFER,b);g.bufferData(g.ARRAY_BUFFER,new Float32Array(a),g.STATIC_DRAW);return b};
const attr=(p,b,st,spec,dv)=>{g.bindBuffer(g.ARRAY_BUFFER,b);let o=0;for(const[n,k]of spec){const l=g.getAttribLocation(p,n);if(l>=0){g.enableVertexAttribArray(l);g.vertexAttribPointer(l,k,g.FLOAT,false,st*4,o*4);g.vertexAttribDivisor(l,dv)}o+=k}};
const quad=buf([0,-1,1,-1,0,1,1,1]);
const shade=(()=>{const v=g.createVertexArray();g.bindVertexArray(v);attr(pS,quad,2,[['q',2]],0);return v})();
const vao=(fill,n)=>{const v=g.createVertexArray();g.bindVertexArray(v);const b=fill();return{v,n,free(){g.deleteVertexArray(v);g.deleteBuffer(b)}}};
const lineBatch=a=>{const d=[];for(const[p,k]of a){const c=p.length>2?[...p[2],...p[3]]:[0,0,0,0,0,0];d.push(...p[0],...p[1],...c,...k)}return vao(()=>{attr(pL,quad,2,[['q',2]],0);const b=buf(d);attr(pL,b,15,[['a',3],['b',3],['c',3],['d',3],['k',3]],1);return b},a.length)};
const hex=h=>[1,3,5].map(i=>parseInt(h.slice(i,i+2),16)/255),lum=c=>.3*c[0]+.59*c[1]+.11*c[2];
const probe=document.createElement('i');probe.hidden=true;const css=n=>{probe.style.color=`var(--${n})`;const m=getComputedStyle(probe).color.match(/[\d.]+/g);return m.slice(0,3).map(x=>x/255)};
const rnd=n=>{let x=Math.imul(n+7,2654435761)>>>0;const h=(x%360)/60,f=i=>{const k=(i+h)%6;return .78-.42*Math.max(0,Math.min(k,4-k,1))};return[f(5),f(3),f(1)]};
function colour(c,main){const s=String(c);if(/^0x2/i.test(s))return hex('#'+s.slice(3));if(s=='16')return main;if(s=='24')return edgeOf(main);const l=LD[s];return l?hex(l[1]):[.5,.5,.5]}
const edgeOf=c=>lum(c)<.2?c.map(v=>v*.6+.34):c.map(v=>v*.22);
function batch(F,main,sel,smooth){
 const t=[],H=hinges(F.f),curve=new Map;for(const h of H.values()){if(h.f.length<2)continue;const w=bend(h)/90*Math.sign(dot(h.f[0].n,sub(h.o[1],h.a))||0);for(const f of h.f)curve.set(f,(curve.get(f)||0)+w/f.p.length)}
 let vn=null;if(smooth){vn=new Map;for(const f of F.f)for(const p of f.p){const k=key(p);(vn.get(k)||vn.set(k,[]).get(k)).push(f.n)}}
 for(const f of F.f){const c=colour(f.c,main),w=f.p.length<4?0:Math.acos(Math.min(1,Math.max(-1,dot(f.n,norm(cross(sub(f.p[2],f.p[0]),sub(f.p[3],f.p[0])))))))*180/Math.PI,k2=w<.01?[.55,.72,.6]:w<1?[.98,.78,.04]:[.71,0,0],q=curve.get(f)||0,k3=q<0?[.12,.35+.0*q,.66].map((v,i)=>.86+(v-.86)*Math.min(1,-q*1.6)):[.84,.47,.14].map(v=>.86+(v-.86)*Math.min(1,q*1.6));
  for(const T of tris(f))for(const p of T){let n=f.n;if(vn){n=norm(vn.get(key(p)).filter(x=>dot(x,f.n)>.7).reduce((a,b)=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]],[0,0,0]))}t.push(...p,...n,...c,...rnd(f.id),...k2,...k3,sel(f)?1:0)}}
 const lc=e=>e.c==24?edgeOf(main):colour(e.c,main),B={F};
 B.t=vao(()=>{const b=buf(t);attr(pT,b,19,[['p',3],['n',3],['k0',3],['k1',3],['k2',3],['k3',3],['s',1]],0);return b},t.length/19);
 B.e=lineBatch(F.e.map(e=>[e.p,lc(e)]));B.c=lineBatch(F.c.map(e=>[e.p,lc(e)]));
 const out=[];for(const f of F.f)if(sel(f))f.p.forEach((a,i)=>out.push([a,f.p[(i+1)%f.p.length]]));
 const cnt=new Map;for(const[a,b]of out){const ka=key(a),kb=key(b),k=ka<kb?ka+kb:kb+ka;cnt.set(k,(cnt.get(k)||0)+1)}
 B.so=lineBatch(out.filter(([a,b])=>{const ka=key(a),kb=key(b);return cnt.get(ka<kb?ka+kb:kb+ka)==1}).map(p=>[p,[0,0,0]]));
 B.sl=lineBatch([...F.e,...F.c.filter(e=>e.top)].filter(sel).map(e=>[e.p.slice(0,2),[0,0,0]]));
 B.free=()=>['t','e','c','so','sl'].forEach(k=>B[k].free());return B}
const axes=v=>{const sy=Math.sin(v.yaw),cy=Math.cos(v.yaw),sp=Math.sin(v.pit),cp=Math.cos(v.pit);return{f:[sy*cp,sp,cy*cp],r:[cy,0,-sy],u:[sy*sp,-cp,cy*sp]}};
/* r = rectangle in css pixels, o = what to show */
function paint(r,v,B,o){const d=o.dpr,X=axes(v),kx=2*v.z/r.w,ky=2*v.z/r.h,kz=1/400,row=(a,k)=>[a[0]*k,a[1]*k,a[2]*k,-dot(a,v.c)*k],R=[row(X.r,kx),row(X.u,ky),row(X.f,kz)],M=[];for(let j=0;j<4;j++)M.push(R[0][j],R[1][j],R[2][j],j==3?1:0);
 const N=[];for(let j=0;j<3;j++)N.push(X.r[j],X.u[j],X.f[j]);
 const vp=[r.x*d,(o.H-r.y-r.h)*d,r.w*d,r.h*d].map(Math.round);g.viewport(...vp);g.scissor(...vp);g.enable(g.SCISSOR_TEST);g.clearColor(0,0,0,0);g.clear(g.COLOR_BUFFER_BIT|g.DEPTH_BUFFER_BIT);g.enable(g.DEPTH_TEST);g.depthFunc(g.LEQUAL);g.enable(g.BLEND);g.blendFuncSeparate(g.SRC_ALPHA,g.ONE_MINUS_SRC_ALPHA,g.ONE,g.ONE_MINUS_SRC_ALPHA);
 const lines=(b,w,c,z=.0005,cond=0,far=0)=>{if(!b||!b.n)return;g.useProgram(pL);g.uniformMatrix4fv(pL.u('m'),false,M);g.uniform2f(pL.u('v'),vp[2]/2,vp[3]/2);g.uniform1f(pL.u('t'),w*d/2);g.uniform1f(pL.u('z'),z);g.uniform1i(pL.u('cond'),cond);g.uniform1f(pL.u('far'),far);g.uniform4f(pL.u('o1'),...(c||[0,0,0,0]));g.bindVertexArray(b.v);g.drawArraysInstanced(g.TRIANGLE_STRIP,0,4,b.n)};
 if(o.floor){lines(o.floor,1,[...o.ink,.24],0,0,75);g.useProgram(pS);g.uniformMatrix4fv(pS.u('m'),false,M);g.uniform4f(pS.u('b'),...o.foot);g.uniform1f(pS.u('y'),24);g.uniform1f(pS.u('a'),o.dark?.6:.2);g.depthMask(false);g.bindVertexArray(shade);g.drawArrays(g.TRIANGLE_STRIP,0,4);g.depthMask(true)};
 if(o.face!=7&&B.t.n){g.useProgram(pT);g.uniformMatrix4fv(pT.u('m'),false,M);g.uniformMatrix3fv(pT.u('r'),false,N);g.uniform1i(pT.u('mode'),o.face);g.uniform3f(pT.u('hold'),...o.hold);g.bindVertexArray(B.t.v);g.enable(g.POLYGON_OFFSET_FILL);g.polygonOffset(1,1);g.drawArrays(g.TRIANGLES,0,B.t.n);g.disable(g.POLYGON_OFFSET_FILL)}
 const lw=o.lw||1.25,E=o.edge,blk=E==4?[.02,.03,.04,1]:o.face==7?[...o.ink,1]:null;if(E!=5&&E!=3)lines(B.e,lw,blk);if(E==0||E==4)lines(B.c,lw,blk,.0005,1);if(E==1)lines(B.c,lw,blk);if(E==3){lines(B.e,1,[...o.ink,.3]);lines(B.c,2,[.56,.12,.46,1])}
 lines(B.so,2.5,[...o.line,1],.0018);lines(B.sl,7,[...o.line,1],.0018);lines(B.sl,4,[...o.hold,1],.0022);
 if(o.pre){lines(o.pre,7,[...o.line,1],.0026);lines(o.pre,4,[...o.hold,1],.003)}
 if(o.pts&&o.pts.n){g.useProgram(pP);g.uniformMatrix4fv(pP.u('m'),false,M);g.uniform1f(pP.u('t'),7*d);g.uniform3f(pP.u('ink'),...o.ink);g.uniform3f(pP.u('hold'),...o.hold);g.bindVertexArray(o.pts.v);g.drawArrays(g.POINTS,0,o.pts.n)}
 g.bindVertexArray(null)}
