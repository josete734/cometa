import{$ as e,D as t,K as n,Q as r,X as i,Y as a,c as o,dt as s,j as c,lt as l,n as u,q as d,st as f,ut as p}from"./layout.js";import{a as m,c as h,d as g,f as _,g as v,h as y,i as b,m as x,n as S,o as C,p as w,r as T,s as E,t as ee,u as te}from"./math.js";var ne=`#version 300 es
out vec2 uv;
void main() {
  vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  uv = vec2(p.x, 1. - p.y);
  gl_Position = vec4(p * 2. - 1., 0, 1);
}`,re=`#version 300 es
precision highp float;
in vec2 uv;
uniform sampler2D picture;
uniform sampler2D chroma;
uniform vec3 levels;
uniform vec3 weights;
out vec4 color;
void main() {
  color.a = 1.;
  if (weights == vec3(0)) {
    // RGB. No graphics card has textures of three bytes, and the browser converts
    // them one pixel at a time: here each pixel is three texels.
    ivec2 at = ivec2(uv * vec2(textureSize(picture, 0) / ivec2(3, 1))) * ivec2(3, 1);
    color.r = texelFetch(picture, at, 0).r;
    color.g = texelFetch(picture, at + ivec2(1, 0), 0).r;
    color.b = texelFetch(picture, at + ivec2(2, 0), 0).r;
    return;
  }
  // Luma of every pixel, and chroma of every four: that of the left column.
  float y = (texture(picture, uv).r - levels.x) * levels.y;
  vec2 left = vec2(.25 / float(textureSize(chroma, 0).x), 0);
  vec2 c = (texture(chroma, uv + left).rg - 128. / 255.) * levels.z;
  color.r = y + 2. * (1. - weights.r) * c.y;
  color.b = y + 2. * (1. - weights.b) * c.x;
  color.g = (y - weights.r * color.r - weights.b * color.b) / weights.g;
}`;function ie(e,t,n){let r=e.createProgram();for(let[i,a]of[[e.VERTEX_SHADER,t],[e.FRAGMENT_SHADER,n]]){let t=e.createShader(i);if(!t)throw Error(`WebGL`);if(e.shaderSource(t,a),e.compileShader(t),!e.getShaderParameter(t,e.COMPILE_STATUS))throw Error(e.getShaderInfoLog(t)??`WebGL`);e.attachShader(r,t)}return e.linkProgram(r),r}var ae=new Map;function D(e,t,n){let r=ae.get(e)??new Map;ae.set(e,r),n?r.set(t,n):r.delete(t);let[i,o]=[...r.values()].reduce((e,t)=>t[0]>e[0]?t:e,[0,0]);a({t:`see`,ch:e,w:i,h:o})}function O(e,t,r){let i=e.getContext(`webgl2`,{alpha:!1,antialias:!1,depth:!1,desynchronized:!0});if(!i)throw Error(`WebGL`);let o=ie(i,ne,re),s=e=>i.getUniformLocation(o,e),c=``;i.useProgram(o),i.uniform1i(s(`chroma`),1);for(let e of[i.TEXTURE0,i.TEXTURE1]){i.activeTexture(e),i.bindTexture(i.TEXTURE_2D,i.createTexture());for(let[e,t]of[[i.TEXTURE_MIN_FILTER,i.LINEAR],[i.TEXTURE_MAG_FILTER,i.LINEAR],[i.TEXTURE_WRAP_S,i.CLAMP_TO_EDGE],[i.TEXTURE_WRAP_T,i.CLAMP_TO_EDGE]])i.texParameteri(i.TEXTURE_2D,e,t)}i.pixelStorei(i.UNPACK_ALIGNMENT,1);let l=()=>{let n=e=>Math.round(e*devicePixelRatio);D(t,e,[n(e.clientWidth),n(e.clientHeight)])},u=new ResizeObserver(l);u.observe(e);let f=n.subscribe(e=>e&&l()),p=d(n=>{let o=new DataView(n,0,12);if(o.getUint8(8)!==t)return;let l=o.getUint16(4,!0),u=o.getUint16(6,!0),d=o.getUint8(9),f=o.getUint8(10),p=new Uint8Array(n,12),m=`${l} ${u} ${d} ${f}`,h=m===c;c=m,h||(e.width=l,e.height=u,i.viewport(0,0,l,u),i.uniform3fv(s(`weights`),d?d===1?[.2126,.7152,.0722]:d===9?[.2627,.678,.0593]:[.299,.587,.114]:[0,0,0]),i.uniform3fv(s(`levels`),f?[0,1,1]:[16/255,255/219,255/224]),r(l,u));let g=(e,t,n,r,a,o)=>{i.activeTexture(e),h?i.texSubImage2D(i.TEXTURE_2D,0,0,0,r,a,n,i.UNSIGNED_BYTE,o):i.texImage2D(i.TEXTURE_2D,0,t,r,a,0,n,i.UNSIGNED_BYTE,o)};g(i.TEXTURE0,i.R8,i.RED,d?l:l*3,u,p),d&&g(i.TEXTURE1,i.RG8,i.RG,l/2,u/2,p.subarray(l*u)),i.drawArrays(i.TRIANGLES,0,3),i.flush(),a({t:`ack`,ch:t,seq:o.getUint32(0,!0)})});return()=>{p(),f(),u.disconnect(),D(t,e)}}function k(e){return e?{x:.0265,y:.0265,guard:.0238,bottom:.015,hull:.064}:{x:.0335,y:.033,guard:.0317,bottom:.018,hull:.08}}function oe([e,t,n]){let r=Math.PI/180,i=Math.sin(e*r),a=Math.cos(e*r),o=Math.sin(t*r),s=Math.cos(t*r),c=Math.sin(n*r),l=Math.cos(n*r),u=[a*l+i*o*c,-i*l+a*o*c,-s*c],d=[i*s,a*s,o];return[u,d,b(u,d)]}function A(e,t,n,r){return[e[0]*n+t[0]*r,e[1]*n+t[1]*r,e[2]*n+t[2]*r]}function se(e,t,n,r,i){let[a,o,s]=e.drone,c=k(t.whoop),l=t.floor,u=!1,d=[0,0,1];if(e.workshop)for(let[e,t,,n,r,c]of i)c>l&&s>=c&&a>=e&&a<=n&&o>=t&&o<=r&&(l=c,u=!0);else if(s-l<.1){let e=E(r,a+.08,o)-E(r,a-.08,o),t=E(r,a,o+.08)-E(r,a,o-.08);d=[-e/.16,-t/.16,1]}if(s-l>.18)return e.drone;let f=Math.abs(m(d,n[0])),p=Math.abs(m(d,n[1])),h=m(d,n[2]),g=c.x*f+c.y*p,_=g+c.guard*Math.hypot(f,p)+.007*Math.abs(h),v=g+c.bottom*h,y=.018*f+.031*p-.022*h,b=Math.max(_,v,y),x=u?Math.max(0,Math.min(1,(c.hull+.08-(s-l))/.08)):0,S=s-x*x*(3-2*x)*Math.max(0,c.hull-b);return[a,o,Math.max(S,l+b)]}function ce(e,t){let n=null,r=1;return(i,a)=>{let o=i.observer;if(!o)return n=null,null;let s=n?.view,c=i.time===void 0||s?.time===void 0?1/60:i.time-s.time+((i.preflight??0)-(s.preflight??0));(!s?.observer||i.epoch!==s.epoch||i.workshop!==s.workshop||o.whoop!==s.observer.whoop||c<0||c>.5||o.eye.some((e,t)=>e!==s.observer?.eye[t]))&&(n=null,r=1);let l=oe(o.angles),u=se(i,o,l,e,t),d=A(u,o.eye,1,-1),f=Math.max(.001,Math.hypot(...d)),p=f<=.001?n?.view.f??[0,1,0]:y(d),h=Math.min(1.38,Math.max(.079,(o.whoop?.177:.206)*(3/f)**.54)),g=n?h+(n.view.tan-h)*Math.exp(-c/.24):h,_=Math.max(g,Math.min(1.55,k(o.whoop).hull/(.32*f))),v=p,x=Math.hypot(v[0],v[1])<1e-4?y([Math.abs(v[2]),0,-v[0]*Math.sign(v[2])]):y([v[1],-v[0],0]),S=[.07,.34,.57,.83];if(n){let e=n.view,t=Math.min(1,Math.max(-1,m(e.f,p))),i=A(e.f,p,1,-t);if(m(i,i)>1e-12){let e=Math.min(Math.acos(t)*Math.exp(-c/.045),Math.atan(.44*_/Math.max(1,a)));v=A(p,y(i),Math.cos(e),Math.sin(e))}let s=A(e.r,v,1,-m(e.r,v));x=y(m(s,s)>1e-9?s:b(v,e.u));let l=Math.hypot(v[0],v[1]);if(l>.012){let e=y([v[1],-v[0],0]),t=b(x,v),n=Math.atan2(m(e,t),m(e,x));Math.abs(n)<3.04&&n!==0&&(r=Math.sign(n));let i=r*Math.min(2.35*c,Math.abs(n)*(1-Math.exp(-c*l*14)));x=A(x,t,Math.cos(i),Math.sin(i))}let u=e.observer?.shafts;for(let e of[0,1,2,3]){let t=e===0||e===3?-1:1,r=(o.shafts[e]+(u?.[e]??0))*.5,i=n.turns[e]+t*r*c;S[e]=i-Math.floor(i)}}let C=m(i.f,l[1]),w=m(i.f,l[2]),T=Math.hypot(C,w),E=T<1e-8?[1,0]:[C/T,w/T];return n={view:{...i,at:o.eye,f:v,r:x,u:b(x,v),tan:_},centre:u,basis:new Float32Array(l.flat()),turns:S,lens:E}}}var j=0,le=1,ue=2,de=3,et=4,tt=8,nt=[[1,-1],[1,1],[-1,-1],[-1,1]],rt=Math.PI*2,it=0xe9ebe5,M=0xb9c2c2,N=1383719,P=3161931,F=7439507,at=0xdd7937,I=0xfb5621,ot=1490654,st=943998,ct=2305590;function lt(e){let t=k(e),n=[],r=[],i=(e,t,r,i,a=0,o=0)=>(n.push(e[0]/1e3,e[1]/1e3,e[2]/1e3,...t,(r>>16)/255,(r>>8&255)/255,(r&255)/255,i,a,o),n.length/12-1),a=(e,t,n,i)=>{r.push(e,t,i,e,i,n)},o=(e,t,n,o,s,c=j,l=10)=>{let u=[t[0]-e[0],t[1]-e[1],t[2]-e[2]],d=Math.hypot(...u),f=y(u),p=y(b(f,Math.abs(f[2])<.9?[0,0,1]:[1,0,0])),m=b(f,p),h=[-f[0],-f[1],-f[2]],g=i(e,h,s,c),_=i(t,f,s,c);for(let u=0;u<=l;u++){let v=rt*u/l,b=[0,0,0],x=[0,0,0],S=[0,0,0],C=[0,0,0];for(let r of[0,1,2])b[r]=p[r]*Math.cos(v)+m[r]*Math.sin(v),x[r]=e[r]+n*b[r],S[r]=t[r]+o*b[r],C[r]=b[r]+(n-o)*f[r]/d;let w=y(C),T=i(x,w,s,c);i(S,w,s,c),i(x,h,s,c),i(S,f,s,c),u&&(a(T-4,T,T-3,T+1),r.push(g,T+2,T-2,_,T-1,T+3))}},s=(e,t,o=j,s=.6)=>{let c=e=>Math.sign(e)*Math.abs(e)**s,l=(t,n)=>{let[r,i,a,o,s]=e[Math.max(0,Math.min(t,e.length-1))],l=rt*n/24;return[r+o*c(Math.cos(l)),i+s*c(Math.sin(l)),a]},u=n.length/12;for(let n=0;n<e.length;n++)for(let e=0;e<24;e++){let r=l(n,e-1),s=l(n,e+1),c=l(n-1,e),d=l(n+1,e),f=y(b([s[0]-r[0],s[1]-r[1],0],[d[0]-c[0],d[1]-c[1],d[2]-c[2]])),p=i(l(n,e),f,t,o);if(n){let t=u+24*n+(e+1)%24;a(p-24,t-24,p,t)}}for(let n of[0,e.length-1]){let[a,s,c]=e[n],u=[0,0,n===0?-1:1],d=i([a,s,c],u,t,o);for(let e=0;e<=24;e++){let a=i(l(n,e),u,t,o);e&&r.push(d,a-1,a)}}},c=(t,n,r,o)=>{let s=e?1.18:1.84,c=(e,r,o,s,c,l=0,u=36)=>{let d=y([s-r,0,e-o]);for(let f=l;f<=u;f++){let u=rt*f/36,p=Math.cos(u),m=Math.sin(u),h=[d[0]*p,d[0]*m,d[2]],g=i([t+e*p,n+e*m,r],h,c,j);i([t+o*p,n+o*m,s],h,c,j),f>l&&a(g-2,g,g-1,g+1)}},l=e?ot:it;c(r,-o+.65,r,o-.65,l),c(r,o-.65,r-.65,o,l),c(r-.65,o,r-s,o,e?8384511:it),c(r-s,o,r-s,-o,e?st:P),c(r-s,-o,r-.65,-o,e?ot:M),c(r-.65,-o,r,-o+.65,l),c(r+.05,-o+.85,r+.05,-o+2.45,e?st:F);let u=n<0?23:5;c(r+.14,-o+1,r+.14,o-.72,n>0?I:P,u,u+8);for(let e of[u+1,u+3,u+5])c(r+.23,-o+1.95,r+.23,o-1.9,n>0?it:F,e,e+1)},l=t.x*1e3,u=t.y*1e3,d=t.guard*1e3,f=e?4.7:6.7,p=e?4.35:6.3,m=f-2.3,h=-1e3*t.bottom;for(let[t,n]of nt){let r=t*l,i=n*u;c(r,i,d,f),o([t*8,n*8,-5],[r,i,-5],e?2.3:3.8,e?1.7:3,e?st:P);for(let a=0;a<3;a++){let s=rt*a/3+t*n*.42,c=[r+Math.cos(s)*(d-.5),i+Math.sin(s)*(d-.5),1-f];o([r,i,-3.5],c,1.55,1,e?ot:M,j,6)}o([r,i,h],[r,i,h+2.9],3.1,3.5,N),o([r,i,h+2.85],[r,i,-5],3.5,p,e?st:M),o([r,i,-6],[r,i,-1.3],p,p,at,le,16),o([r,i,-2],[r,i,m],p+.12,p-.22,P,le,16),o([r,i,m],[r,i,m+1.35],p*.66,p*.57,N),o([r,i,m+1.36],[r,i,m+1.84],1.65,1.39,F,le,6);let a=i+n*d;if(o([r-4.8,a,.65],[r+4.8,a,.65],2.18,2.18,N),o([r-3.8,a+n*1.62,.65],[r+3.8,a+n*1.62,.65],1.42,1.42,n>0?0xcdfff9:0xff2415,de),!e)for(let e of[.68,2.46]){let t=Math.cos(e)*(d-.85),n=Math.sin(e)*(d-.85);o([r-t,i-n,f-.1],[r,i,f+2],.92,.74,M,j,6),o([r,i,f+2],[r+t,i+n,f-.1],.74,.92,M,j,6)}}if(e){s([[0,-3,-14.8,7.5,23],[0,-3,-13.1,9,24.5],[0,-3,-7,9,24.5],[0,-3,-6.2,8,24]],P),s([[0,-5,-14.95,9.2,4],[0,-5,-4.8,9.2,4]],I),s([[0,0,-6,11,15],[0,0,-3,15,17],[0,0,2,14,16]],ct),s([[0,2,0,14.4,17.4],[0,2,7,13.3,17],[0,3,14,10.6,14.1],[0,5,20,7.3,9.1],[0,5,21.5,4.2,6]],I,tt,.78),s([[0,1.8,19.5,5,7.5],[0,2.4,21.2,4.5,7.4],[0,2.5,21.9,3.8,7.1]],P),o([0,-4,21.85],[0,4.5,21.85],.62,.62,ot);for(let e of[-1,1])o([e*13,9,0],[e*9.8,6,16],1.88,1.51,P),o([e*13,-9,0],[e*9.8,6,16],2.1,1.45,P),o([e*12.5,3,12],[e*13.3,3,12],1.35,1.35,F,le,6),o([e*5,-12,6],[e*6,-19,12],1.3,.8,F,le);o([0,-8,6],[0,-28,20],1.26,.95,N),o([0,-28,20],[0,-36,25],2.25,2.25,P),o([-5,-16,3],[5,-16,3],1.65,1.65,0xff3316,de)}else{s([[0,0,-16,10,26],[0,0,-13,15.2,34],[0,0,-6,18.3,43],[0,0,1,18.7,46]],P),s([[0,-4,-16.5,10,29],[0,-4,-13,12.5,31],[0,-4,-10,13,31]],M),s([[0,0,0,19,45],[0,0,6,19.5,46],[0,-1,13,16.3,42],[0,-1,18,11,33],[0,0,19.3,7,27]],it,tt),s([[0,-5,18.9,5.4,21],[0,-5,19.7,4.7,19]],P),s([[0,-7,19.7,3.4,15.2],[0,-7,19.88,3.3,15]],I),o([0,-15,19.84],[0,-15,20.2],2.65,2.65,P,j,16);for(let e=0;e<4;e++)o([0,-7+3.1*e,19.98],[0,-7+3.1*e,20.22],.84,.84,0xbefff3,de);for(let e of[-1,1]){o([e*13,23,5],[e*12,43,0],4.6,3.8,P),o([e*12,43,0],[e*8,43,0],3.72,3.3,F,le);for(let t=0;t<4;t++)o([e*16.8,-20+t*4,11],[e*18.6,-21+t*4,5],1.28,1.28,N,j,6);o([e*10,-39,-5],[e*15,-44,3],2,1.8,M)}o([-8,-45,2],[8,-45,2],3.2,3.2,P),o([-6,-47,2],[6,-47,2],1.65,1.65,0xff271d,de),o([0,8,-14],[0,8,-17],5.2,4.35,N),o([0,8,-17],[0,8,-17.4],3.45,3.3,1653585,ue)}let g=e?15:45,_=e?11:0,v=e=>[0,g+e,_],x=e?6.4:9.8,S=x*1.13,C=e?5.3:7;s([[0,g-1,_-x,S-2,C-1.6],[0,g-1,_-x+2,S,C],[0,g-1,_+x-2,S,C],[0,g-1,_+x,S-2,C-1.6]],N,10),o(v(2.5),v(6),x,x,P,10,24),o(v(6),v(6.7),x,x*.88,F,11,24),o(v(6.7),v(7.7),x*.88,x*.84,N,11,24),o(v(7.7),v(8.15),x*.68,x*.65,1324624,12,24),o(v(8.15),v(8.3),x*.41,x*.36,660514,12,24);let w=r.length;for(let[t,[r,o]]of nt.entries()){let s=n.length/12;for(let n of[-1,1])for(let a of[-1,1]){let s=d-(e?2.1:2.65);i([r*l+a*s,o*u+n*s,m],[0,0,1],e?0xf3ebd8:2304306,et+t,a,n)}a(s,s+1,s+2,s+3)}return{vertices:new Float32Array(n),indices:new Uint16Array(r),opaque:w}}function L(e){let t=e;return()=>(t=Math.imul(t,1664525)+0x3c6ef35f>>>0)/4294967296}function ut(e=512){let t=L(146),n=new Uint8Array(e*e*4);for(let e=0;e<n.length;e+=4)n[e]=t()*255,n[e+1]=128,n[e+2]=128,n[e+3]=t()*255;let r=(t,n)=>((n+e)%e*e+(t+e)%e)*4;for(let i=0;i<e*7;i++){let i=t()*e,a=t()*e,o=.8+t()**3*4,s=o*(.45+t()*.42),c=t()*Math.PI,l=Math.cos(c),u=Math.sin(c),d=110+t()*78,f=Math.ceil(1.6*o);for(let e=Math.floor(a)-f;e<=a+f;e++)for(let c=Math.floor(i)-f;c<=i+f;c++){let f=((c-i)*l-(e-a)*u)/o,p=((c-i)*u+(e-a)*l)/s,m=f*f+p*p,h=.32*(c-i)+.9*(e-a),g=r(c,e)+1;m<1?n[g]=Math.max(12,Math.min(255,d+h*95/o+t()*26)):m<1.95&&h<0&&(n[g]=35+(m-1)*92)}}for(let i=0;i<e*5;i++){let i=t()*e,a=t()*e,o=t()*Math.PI*2,s=3+t()**2*17,c=92+t()*161;for(let e=0;e<s;e++){let t=Math.round(i+e*Math.cos(o)),s=Math.round(a+e*Math.sin(o));n[r(t,s-1)+2]=62,n[r(t,s)+2]=c}}return n}function dt(e=2048){let t=L(5021),[n,r]=nn(e,e),i=e/1024;r.fillStyle=`hsl(33,25%,37%)`,r.fillRect(0,0,e,e);let a=(t,n,r,i)=>{for(let a of[-e,0,e])for(let o of[-e,0,e]){let[s,c]=[t+a,n+o];s>-r&&s<e+r&&c>-r&&c<e+r&&i(s,c)}};for(let n=0;n<2600;n++){let n=(.8+4.4*t()**4)*i,o=`hsl(${28+14*t()},${10+16*t()}%,${30+36*t()}%)`,s=t()*3.14;a(t()*e,t()*e,n+2,(e,t)=>{r.fillStyle=`hsla(28,30%,14%,0.5)`,r.beginPath(),r.ellipse(e-.2*n,t+.5*n,n,n*.8,s,0,7),r.fill(),r.fillStyle=o,r.beginPath(),r.ellipse(e,t,n,n*.72,s,0,7),r.fill()})}let o=new Map,s=(e,t,n,r,i,a)=>{let[s,c]=[Math.cos(n),Math.sin(n)],l=o.get(a)??new Path2D;o.set(a,l),l.moveTo(e,t),l.quadraticCurveTo(e+s*r*.55-c*i,t+c*r*.55+s*i,e+s*r,t+c*r)},c=()=>{for(let[e,t]of o){let[n,a]=e.split(`|`);r.lineWidth=Number(n)*i,r.strokeStyle=a,r.stroke(t)}o.clear()};for(let n=0;n<9e3;n++){let n=(3+17*t()**2)*i,r=22+6*Math.floor(8*t()),[o,c]=[t()*6.28,(t()-.5)*.3*n];a(t()*e,t()*e,n,(e,t)=>s(e,t,o,n,c,`0.9|hsl(38,24%,${r}%)`))}c();for(let n=0;n<980;n++){let n=.35+(t()-.5)*1.5,o=(.5+.85*t())*i,l=t()<.11,u=t(),d=[];for(let e=0;e<36;e++){let r=e/36,i=n+(t()+t()+t()-1.5)*1.9*(1-.35*r),a=19+34*r**.8+11*u+12*t(),s=l?`hsl(${62+18*t()},${18+14*t()}%,${a*.68}%)`:`hsl(${35+11*t()},${26+18*t()}%,${a}%)`;d.push([i,(22+46*t())*o,(t()-.5)*20*o,t(),`${.7+.8*t()}|${s}`])}a(t()*e,t()*e,80*o,(e,t)=>{r.fillStyle=`hsla(30,32%,12%,0.3)`,r.beginPath(),r.arc(e,t,17*o,0,7),r.fill();for(let[n,r,i,a,c]of d){let l=9*o*a;s(e+l*Math.cos(n*3),t+l*Math.sin(n*3),n,r,i,c)}c()})}return n}function en(e=512){let t=L(88),n=(n,r,i)=>{let a=new Float32Array(e*e);for(let o=0,s=n,c=1;o<r;o++,s*=2,c*=i){let n=Float32Array.from({length:s*s},t),r=(e,t)=>n[t%s*s+e%s];for(let t=0;t<e;t++){let n=t*s/e,i=Math.floor(n),o=n-i,l=o*o*(3-2*o);for(let n=0;n<e;n++){let o=n*s/e,u=Math.floor(o),d=o-u,f=d*d*(3-2*d),p=r(u,i)+(r(u+1,i)-r(u,i))*f,m=r(u,i+1)+(r(u+1,i+1)-r(u,i+1))*f;a[t*e+n]=a[t*e+n]+c*(p+(m-p)*l-.5)}}}return a},r=n(5,6,.62),i=n(2,5,.6),a=new Uint8Array(e*e*4),o=e=>Math.max(0,Math.min(255,Math.round(127.5+127.5*e))),s=(t,n)=>r[(n+e)%e*e+(t+e)%e];for(let t=0;t<e;t++)for(let n=0;n<e;n++){let r=(t*e+n)*4;a[r]=o((s(n-1,t)-s(n+1,t))*3.1),a[r+1]=o((s(n,t-1)-s(n,t+1))*3.1),a[r+2]=o(s(n,t)*.95),a[r+3]=o(i[t*e+n]*1.15)}return a}function tn(){let e=L(703),[t,n]=nn(1024,256);n.lineCap=`round`;for(let t=0;t<4;t++){let r=t===2;n.setTransform(1,0,0,1,t*256,0);let i=r?46:120;for(let a=0;a<i;a++){let o=a/i,s=128+(e()+e()-1)*84,c=(e()+e()-1)*92+10,l=Math.max(6,Math.min(250,s+c)),u=r?14+110*e():40+Math.abs(l-128)*.62+120*e()**1.4,d=t===3?e()<.55:e()<.08,f=30+30*o+13*e();if(n.strokeStyle=d?`hsl(${64+e()*20},${17+e()*13}%,${f*.7}%)`:`hsl(${36+e()*10},${25+e()*18}%,${f}%)`,n.lineWidth=r?1+.7*e():1.1+1.7*e(),n.beginPath(),n.moveTo(s,256),n.quadraticCurveTo(s+c*.22,u+(256-u)*.34,l,u),n.stroke(),r||e()<.07)for(let t=0;t<5;t++){let r=6+6*t;rn(n,l-c*.05*t,u+r,1.1+(t%2?1.1:0)+.3*e(),7,.24,`#cdb98a`)}}}return t}function nn(e,t){let n=document.createElement(`canvas`);n.width=e,n.height=t;let r=n.getContext(`2d`,{willReadFrequently:!0});if(!r)throw Error(`canvas`);return[n,r]}function rn(e,t,n,r,i,a,o){let[s,c]=[Math.cos(r)*i,Math.sin(r)*i],l=(e,r)=>[t+s*e-c*r,n+c*e+s*r];e.fillStyle=o,e.beginPath(),e.moveTo(t,n),e.bezierCurveTo(...l(.28,-a),...l(.8,-a*.8),...l(1,0)),e.bezierCurveTo(...l(.8,a*.8),...l(.28,a),t,n),e.fill()}function an(){let e=L(1733),[t,n]=nn(1024,1024),r=(e,t,n)=>`hsl(${e},${t}%,${n}%)`;for(let t=0;t<4;t++){let[i,a]=[(t&1)*512+256,(t>>1)*512+256],o=(e,t,o,s,c)=>{n.beginPath(),n.moveTo(i+e,a+t),n.lineTo(i+o,a+s),n.lineWidth=c,n.strokeStyle=r(32,14,15),n.stroke()},s=t===3,c=(e,t,o,c,l)=>{let u=s?12+11*l():18+12*l(),d=s?14+6*c+12*l():7+6*c+12*l(),f=c===2&&l()<.2?r(84,10,40+14*l()):r((s?66:80)+26*l(),(s?22:17)+10*l(),d);rn(n,i+e,a+t,o,u,s?.2:.29,f)};for(let l=0;l<3;l++){let u=8-l;for(let d=0;d<u;d++){let f=6.2832*(d+.9*e())/u+l,p=(118+116*e())*(1-.07*l),[m,h]=[Math.cos(f),Math.sin(f)];l&&o(0,0,m*p*.9,h*p*.9,2.4-.5*l);for(let u=0;u<4;u++){let d=p*(.22+.2*u+.1*e()),g=f+(u%2?1:-1)*(.45+.5*e()),_=Math.min(p*(.52-.07*u),236-d),[v,y]=[m*d,h*d],[b,x]=[Math.cos(g)*_,Math.sin(g)*_];if(l&&o(v,y,v+b,y+x,1.3),t===2){for(let t of[.45,.75,1]){let[o,s]=[i+v+b*t,a+y+x*t];for(let t=0;t<34;t++){let t=g+(e()+e()-1)*1.9,i=24+32*e();n.beginPath(),n.moveTo(o,s),n.lineTo(o+Math.cos(t)*i,s+Math.sin(t)*i),n.lineWidth=1.5,n.strokeStyle=r(74+22*e(),21+12*e(),12+8*l+11*e()),n.stroke()}}continue}let S=s?17:12;for(let t=0;t<S;t++){let n=(t+e())/S,r=g+(t%2?1:-1)*(.35+.95*e());c(v+b*n,y+x*n,r,l,e)}}}}let l=L(t+1);for(let e=0;t!==2&&e<40;e++){let[t,n,r]=[6.2832*l(),32*Math.sqrt(l()),6.2832*l()],[i,a]=[Math.cos(t)*n-12*Math.cos(r),Math.sin(t)*n-12*Math.sin(r)];c(i,a,r,1+(e&1),l)}}return t}function on(e,t,n=1024){let r=new Uint8Array(n*n*2),i=n/(2*t);for(let{stand:t}of e)for(let e=0;e<t.length;e+=8){let a=n/2+t[e]*i,o=n/2+t[e+1]*i,s=t[e+4]*1.36*i,c=Math.max(1.45,t[e+5]*3.2*i);for(let e=Math.max(0,Math.floor(o-s));e<Math.min(o+s,n);e++)for(let t=Math.max(0,Math.floor(a-s));t<Math.min(a+s,n);t++){let i=(e+.5-o)**2+(t+.5-a)**2;if(i>=s*s)continue;let l=2*(e*n+t);r[l]=Math.max(r[l],233*(1-i/(s*s))**1.5),r[l+1]=Math.max(r[l+1],255*Math.exp(-i/(c*c)))}}return r}var R=[1.05,.53],z=`#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
`,B=`
uniform vec3 u_sun;
uniform float u_exposure;
uniform float u_time;
// What a horizontal surface gets from the sky and from the sun.
const vec3 SKYLIGHT = vec3(0.215, 0.285, 0.395);
const vec3 SUNSHINE = vec3(1.42, 1.22, 0.93);
vec3 linear(vec3 c) { return pow(clamp(c, 0.0, 1.0), vec3(2.2)); }
vec3 screen(vec3 c) {
  // A soft shoulder keeps sunlit straw from clipping to white.
  c *= u_exposure;
  c = c * (1.0 + c / 3.6) / (1.0 + c / 1.68);
  return pow(clamp(c * 1.12, 0.0, 1.0), vec3(1.0 / 2.2));
}
// The light that gives a colour of a photo back once it goes through screen().
vec3 scene(vec3 c) {
  c = pow(c, vec3(2.2)) / 1.12;
  vec3 b = 1.0 - c / 1.68;
  return 1.8 * (sqrt(b * b + c / 0.9) - b);
}
// Fitted to the horizon of the photographed sky: the hills fade into it without a seam.
vec3 haze(vec3 dir) {
  float towards = 0.5 + 0.5 * dot(normalize(dir.xy + 1e-5), normalize(u_sun.xy));
  return scene(mix(vec3(0.588, 0.651, 0.694), vec3(0.851, 0.918, 0.957), towards * towards));
}
vec3 fogged(vec3 col, vec3 from_eye) {
  float d = length(from_eye);
  float fog = (1.0 - exp(-d / 2100.0)) * (1.0 - 0.45 * clamp(from_eye.z / 160.0, 0.0, 1.0));
  return mix(col, haze(from_eye), fog);
}
float hash21(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}
float vnoise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  vec2 s = f * f * (3.0 - 2.0 * f);
  float a = hash21(i);
  float b = hash21(i + vec2(1.0, 0.0));
  float c = hash21(i + vec2(0.0, 1.0));
  float d = hash21(i + vec2(1.0, 1.0));
  return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}
`,sn=`
uniform bool u_wind;
uniform float u_windTime;
vec2 breeze(vec2 en) {
  if (!u_wind) return vec2(0.0);
  float t = u_windTime + dot(en, vec2(0.022, 0.013));
  float along = 1.2 * sin(0.37 * t) + 0.6 * sin(1.13 * t + 1.0);
  float across = 0.5 * sin(0.71 * t + 2.0);
  return vec2(2.82, 1.03) + vec2(0.94, 0.342) * along + vec2(0.342, -0.94) * across;
}`,cn=`
uniform sampler2D u_heights;
uniform vec4 u_grid; // west, south, cell
uniform sampler2D u_ortho0;
uniform sampler2D u_ortho1;
uniform sampler2D u_ortho2;
uniform vec4 u_xform[3]; // home u, v; photo widths and heights per metre
uniform vec2 u_edge[3];
uniform vec3 u_mean;

float height(vec2 en) {
  ivec2 size = textureSize(u_heights, 0);
  vec2 g = clamp((en - u_grid.xy) / u_grid.z, vec2(0.0), vec2(size - 1));
  ivec2 i = min(ivec2(floor(g)), size - 2);
  vec2 f = g - vec2(i);
  float a = texelFetch(u_heights, i, 0).r;
  float b = texelFetch(u_heights, i + ivec2(1, 0), 0).r;
  float c = texelFetch(u_heights, i + ivec2(0, 1), 0).r;
  float d = texelFetch(u_heights, i + ivec2(1, 1), 0).r;
  return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}
// Coarse to fine: each photo fades into the wider one at its edge.
#define LAYER(tex, n) { \\
  vec2 uv = vec2(u_xform[n].x + en.x * u_xform[n].z, u_xform[n].y - en.y * u_xform[n].w); \\
  vec2 edge = clamp(min(uv, 1.0 - uv) / u_edge[n], 0.0, 1.0); \\
  col = mix(col, texture(tex, uv).rgb, min(edge.x, edge.y)); }
vec3 photo(vec2 en) {
  vec3 col = u_mean;
  LAYER(u_ortho2, 2)
  LAYER(u_ortho1, 1)
  LAYER(u_ortho0, 0)
  return col;
}
`,ln=`
uniform highp sampler2DShadow u_shadow;
uniform highp sampler2DShadow u_close;
uniform mat4 u_focus;
uniform sampler2D u_canopy;
uniform mat4 u_light;
// 1 in the sun, 0 in the shade of a tree.
float lit(vec3 world, float bias) {
  vec3 p = (u_light * vec4(world, 1.0)).xyz * 0.5 + 0.5;
  vec3 q = (u_focus * vec4(world, 1.0)).xyz * 0.5 + 0.5;
  float edge = max(abs(q.x - 0.5), abs(q.y - 0.5));
  // Linear depth comparison gives four-tap PCF per lookup. A tighter
  // second projection keeps the small gaps between branches near home.
  float clear = 1.0;
  if (edge < 0.5) {
    q.z -= bias * 0.19;
    clear = texture(u_close, q);
    if (edge < 0.42) return clear;
  }
  float border = min(min(p.x, 1.0 - p.x), min(p.y, 1.0 - p.y));
  p.z -= bias * 0.52;
  float farLight = mix(1.0, texture(u_shadow, p), smoothstep(0.01, 0.05, border));
  return mix(clear, farLight, smoothstep(0.42, 0.5, edge));
}
// How much of the sky the crowns above take away.
float canopy(vec2 en) {
  return texture(u_canopy, en / 520.0 + 0.5).r * (1.0 - smoothstep(245.0, 260.0, max(abs(en.x), abs(en.y))));
}
`,un=`
uniform vec4 u_aircraft; // centre, guard radius in metres. Zero radius in FPV.
uniform mat3 u_body;
float aircraftShadow(vec3 p, vec3 n, float direct) {
  vec3 delta = u_aircraft.xyz - p;
  float above = dot(delta, n);
  if (above <= 0.0 || above >= 14.0) return 1.0;
  float radius = u_aircraft.w;
  float contact = exp(-above * 9.0) * (1.0 - smoothstep(radius, 3.2 * radius + 0.33 * above, length(delta - n * above)));
  float along = dot(delta, u_sun);
  vec3 ray = delta - u_sun * along;
  float soft = 0.0018 + 0.009 * max(0.0, along);
  float primary = 1.0;
  if (direct > 0.001 && along > 0.0 && length(ray) < 3.1 * radius + soft) {
    vec2 axle = radius < 0.025 ? vec2(0.0265) : vec2(0.0335, 0.033);
    float hull = 1.0 - smoothstep(0.55 * radius, 1.35 * radius + soft, length(ray));
    float duct = 0.0;
    for (int i = 0; i < 4; i++) {
      vec2 side = vec2(i < 2 ? 1.0 : -1.0, (i & 1) == 1 ? 1.0 : -1.0);
      vec3 rotor = delta + u_body * vec3(axle * side, 0.0);
      float d = length(rotor - u_sun * dot(rotor, u_sun));
      float guard = 1.0 - smoothstep(0.002, 0.003 + soft, abs(d - radius * 0.88));
      float disk = 1.0 - smoothstep(radius * 0.15, radius + soft, d);
      duct = max(duct, 0.58 * disk + 0.61 * guard);
    }
    primary -= min(1.0, 1.6 * direct) * exp(-along / 2.45) * min(0.78, max(hull, duct));
  }
  return primary * (1.0 - 0.63 * contact);
}
`,dn=`${z}
out vec2 ndc;
void main() {
  ndc = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
  gl_Position = vec4(ndc, 0.0, 1.0);
}`,er=`${z}${B}
in vec2 ndc;
out vec4 color;
uniform sampler2D u_dome; // north first, clockwise, from the zenith down to the horizon
uniform vec3 u_f;
uniform vec3 u_r; // times the tangent of half the field of view
uniform vec3 u_u;
// Four bilinear lookups that add up to a cubic one: no squares when the pilot's eye zooms in.
vec3 dome(vec2 uv) {
  vec2 size = vec2(textureSize(u_dome, 0));
  vec2 p = uv * size - 0.5;
  vec2 f = fract(p);
  p -= f;
  vec2 w0 = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0;
  vec2 w1 = (4.0 + f * f * (3.0 * f - 6.0)) / 6.0;
  vec2 w3 = f * f * f / 6.0;
  vec2 g1 = 1.0 - w0 - w1;
  vec2 a = (p - 0.5 + w1 / (w0 + w1)) / size;
  vec2 b = (p + 1.5 + w3 / g1) / size;
  return mix(mix(textureLod(u_dome, a, 0.0).rgb, textureLod(u_dome, vec2(b.x, a.y), 0.0).rgb, g1.x),
    mix(textureLod(u_dome, vec2(a.x, b.y), 0.0).rgb, textureLod(u_dome, b, 0.0).rgb, g1.x), g1.y);
}
void main() {
  vec3 dir = normalize(u_f + u_r * ndc.x + u_u * ndc.y);
  vec2 at = vec2(atan(dir.x, dir.y) / 6.2831853, 1.0 - asin(clamp(dir.z, 0.0, 1.0)) / 1.5707963);
  color = vec4(screen(scene(dome(at))), 1.0);
}`,tr=`
float track(vec2 p) {
  float n = p.y;
  float x = -15.1 - 0.279 * n + 2.27 * smoothstep(10.0, 35.0, n) - 4.3 * smoothstep(48.0, 68.0, n)
    + 0.42 * sin(0.29 * n + 0.42);
  return abs(p.x - x) + 8.0 * smoothstep(47.0, 60.0, abs(n - 19.0));
}`,nr=`${z}${cn}
layout(location = 0) in vec2 a_xy;
uniform mat4 u_vp;
uniform vec2 u_origin;
out vec3 v_world;
out vec3 v_normal;
void main() {
  vec2 en = u_origin + a_xy;
  float d = max(u_grid.z, 0.5);
  float dx = (height(en + vec2(d, 0.0)) - height(en - vec2(d, 0.0))) / (2.0 * d);
  float dy = (height(en + vec2(0.0, d)) - height(en - vec2(0.0, d))) / (2.0 * d);
  v_world = vec3(en, height(en));
  v_normal = vec3(-dx, -dy, 1.0);
  gl_Position = u_vp * vec4(v_world, 1.0);
}`,rr=`${z}${B}${sn}${cn}${ln}${tr}${un}
uniform sampler2D u_detail;
uniform sampler2D u_meadow;
uniform sampler2D u_relief;
uniform vec3 u_straw; // mean of the meadow
const float MEADOW_M = ${2.9.toFixed(2)};
const float RELIEF_M = ${11.7.toFixed(2)};
in vec3 v_world;
in vec3 v_normal;
out vec4 color;
uniform vec3 u_eye;
uniform vec3 u_drone;
uniform vec3 u_walker; // east, north, present
// Averaged over the pixel. At a grazing angle it is metres long, and a single
// lookup would draw the gaps between the leaves as a comb.
float sunlight(vec3 p) {
  vec3 x = dFdx(p);
  vec3 y = dFdy(p);
  vec3 along = dot(x, x) > dot(y, y) ? x : y;
  along *= min(1.0, 3.0 / max(length(along), 1e-4));
  vec3 d = vec3(0.049, 0.025, 0.0);
  vec3 t = vec3(0.025, -0.049, 0.0);
  return 0.25 * (lit(p + 0.375 * along + d, 0.0014) + lit(p - 0.375 * along - d, 0.0014)
    + lit(p + 0.125 * along + t, 0.0014) + lit(p - 0.125 * along - t, 0.0014));
}
void main() {
  vec2 en = v_world.xy;
  vec3 mosaic = photo(en);
  vec3 ray = v_world - u_eye;
  float dist = length(ray);
  float footprint = max(length(dFdx(en)), length(dFdy(en)));
  // Two copies of each material at unrelated angles and sizes: no tile shows from the air.
  vec4 lie = texture(u_relief, en / RELIEF_M);
  vec4 roll = texture(u_relief, mat2(0.31, 0.12, -0.12, 0.31) * en / RELIEF_M);
  float dry = lie.a + roll.a - 1.0;
  float tussock = lie.b + 0.7 * (roll.b - 0.5);
  float which = smoothstep(0.42, 0.58, lie.a);
  vec3 straw = mix(texture(u_meadow, en / MEADOW_M).rgb,
    texture(u_meadow, mat2(0.47, -0.62, 0.62, 0.47) * en / MEADOW_M).rgb, which);
  straw /= u_straw;
  vec4 detail = texture(u_detail, en * vec2(0.185, -0.185)) - 0.5;
  vec4 fleck = texture(u_detail, mat2(0.52, 0.22, 0.22, -0.52) * en) - 0.5;
  float grit = detail.r * 0.61 + fleck.a * 0.47;
  float gravel = grit + detail.g * 1.48 + fleck.g * 1.16;

  // The photo says what grows where; the materials, what it looks like up close.
  // Beaten earth is the only thing on it brighter than straw.
  float bare = smoothstep(0.535, 0.70, mosaic.g + 0.10 * dry);
  float worn = smoothstep(0.52, 0.80, 0.5 + 0.55 * dry + 0.42 * (0.5 - tussock)) * (1.0 - bare);
  float road = track(en);
  float rutDist = abs(road - 0.89 + 0.10 * (tussock - 0.5) + 0.12 * dry);
  float path = (1.0 - smoothstep(1.14, 2.20, road + 0.35 * lie.a)) * smoothstep(0.48, 0.71, mosaic.g);
  float fine = 1.0 - smoothstep(0.06, 0.29, footprint);
  float rut = (1.0 - smoothstep(0.07, 0.31 + footprint * 0.24, rutDist)) * (0.62 + 0.38 * fine);
  float ridge = (1.0 - smoothstep(0.0, 0.06 + footprint, abs(rutDist - 0.21))) * fine;
  float berm = 1.0 - smoothstep(0.12, 0.68, road);

  // What is dark on the photo is a bush and its shadow: under the ones that
  // stand here it is shade, and without one, low growth. Never a hole.
  float scrub = 1.0 - smoothstep(0.30, 0.47, mosaic.g);
  vec3 ground = linear(mix(mosaic, vec3(0.45, 0.46, 0.38), 0.62 * scrub));
  vec3 pasture = ground * mix(vec3(1.24, 1.05, 0.70), vec3(1.02, 1.06, 0.62), smoothstep(0.02, 0.34, -dry));
  pasture *= mix(vec3(1.0), straw, 0.86) * (1.0 + 0.30 * dry + 0.62 * (tussock - 0.5)) * (1.0 + 0.55 * grit);
  vec3 earth = ground * vec3(1.16, 0.99, 0.78) * max(0.2, 1.0 + 0.72 * gravel) * (1.0 + 0.16 * dry);
  vec3 albedo = mix(pasture, earth, max(bare, 0.62 * worn));
  albedo *= 1.0 + path * (0.062 - 0.47 * rut + 0.14 * ridge - 0.18 * berm);
  vec3 bumps = vec3((lie.xy - 0.5) * 2.1 + mat2(0.93, -0.37, 0.37, 0.93) * (roll.xy - 0.5) * 1.1, 0.0)
    * (1.0 - 0.72 * max(bare, path));
  // Clumps cast a short, diffuse contact. Use exactly the same jittered cells
  // as the tall grass and taper their contribution away with the mesh.
  if (dist < 23.0 && length(en) > 2.3) {
    vec2 cell = floor(en / 0.53 + 0.5);
    vec2 jitter = vec2(hash21(cell), hash21(cell + 17.0)) - 0.5;
    vec2 centre = (cell + jitter * 0.76) * 0.53;
    vec2 q = en - centre + u_sun.xy * 0.055;
    float coverAtRoot = smoothstep(0.08, 0.48, hash21(cell + 8.0) + vnoise(centre * 0.62) * 0.96 +
          (1.0 - smoothstep(0.53, 0.75, mosaic.g)) * 0.64 - 0.69);
    float shadow = exp(-dot(q, q) * 93.0) * coverAtRoot * (1.0 - smoothstep(15., 23., dist));
    albedo *= 1.0 - 0.44 * shadow * smoothstep(1.18, 2.1, road);
  }

  // The take-off pad, 2.3 m, as the core draws it.
  float home = length(en);
  if (home < 2.3) {
    vec2 a = abs(en);
    float h = min(max(abs(a.x - 0.675) - 0.125, a.y - 1.0), max(a.x - 0.8, a.y - 0.12));
    float edge = min(abs(home - 1.95) - 0.1, h);
    float aa = clamp(0.52 * fwidth(edge), 0.0007, 0.07);
    float mark = 1.0 - smoothstep(-aa, aa, edge);
    float stain = vnoise(en * 2.4) * 0.24 + vnoise(en * 16.0) * 0.12;
    float close = 1.0 - smoothstep(0.00055, 0.0018, footprint);
    float weave = sin(en.x * 1830.0) * sin(en.y * 1830.0) * close;
    vec2 weaveUV = mat2(1.0, -0.5, 0.5, 1.0) * en * 1.24;
    vec2 fibre = texture(u_detail, weaveUV).ra - 0.5;
    float flecks = max(0.0, vnoise(en * 210.0) * 0.7 + fibre.g - 0.61);
    float wear = 0.82 + stain + 0.27 * grit + 0.11 * weave + 0.20 * fibre.r - 0.77 * flecks;
    vec3 pad = linear(mix(vec3(0.185, 0.229, 0.26), vec3(0.855, 0.844, 0.798), mark)) * wear;
    // At touchdown the lens is only centimetres above the H. Its stitched
    // edging follows the crossbar and the two uprights all the way around.
    vec2 stitch = vec2(abs(fract((en.x + en.y) * 113.0) - 0.5) * 0.00885, edge + 0.004);
    float seam = 1.0 - smoothstep(0.00046, 0.0012 + aa, abs(stitch.y));
    float thread = 1.0 - smoothstep(0.00030, 0.00064 + aa, length(vec2(max(0.0, stitch.x - 0.0026), stitch.y)));
    pad *= 1.0 + (0.32 * thread - 0.46 * seam) * (1.0 - smoothstep(0.0009, 0.004, footprint));
    // Raised edge, radial folds and brass eyelets in the landing mat.
    float fold = min(min(a.x, a.y), abs(a.x - a.y) * 0.707);
    pad *= 1.0 - 0.21 * (1.0 - smoothstep(0.0, 0.017 + footprint, fold));
    pad *= 1.0 - 0.29 * (1.0 - smoothstep(0.0, 0.026 + footprint, abs(home - 2.145)));
    if (abs(home - 2.19) < 0.029 && fold < 0.03) {
      float d = length(vec2(home - 2.19, fold));
      if (d < 0.027) pad = d < 0.014 ? vec3(0.028) : vec3(0.53, 0.36, 0.16);
    }
    albedo = mix(albedo, pad, 1.0 - smoothstep(2.22, 2.30, home));
  }

  // On the mat there are no tussocks.
  vec3 n = normalize(normalize(v_normal) + bumps * smoothstep(2.2, 2.6, home));
  float sun = max(dot(n, u_sun), 0.0) * sunlight(v_world);
  float shade = canopy(en);
  float contact = texture(u_canopy, en / 520.0 + 0.5).g;
  // Dappled light between branches, with the same gusts as the leaf layer.
  if (shade > 0.001) {
    vec2 gaps = en + breeze(en) * (0.016 * sin(u_time * 2.23 - en.x * 1.4));
    sun += (1.0 - sun) * shade * 0.51 * smoothstep(0.52, 0.92, vnoise(gaps * 3.8));
  }
  // Straight down the sun every blade hides its own shadow: the bright patch
  // that follows the shadow of a drone.
  float behind = max(dot(ray / dist, -u_sun), 0.0);
  vec3 light = (SKYLIGHT * (1.0 - 0.48 * shade)
      + SUNSHINE * sun * (1.0 - 0.23 * shade) * (0.94 + 0.30 * pow(behind, 14.0)))
    * (1.0 - 0.94 * contact);

  // The drone's shadow along the sun's ray: the higher, the wider and fainter.
  float agl = max(u_drone.z - v_world.z, 0.0);
  if (u_aircraft.w > 0.0) {
    light *= aircraftShadow(v_world, n, sun);
  } else if (agl < 24.0) {
    vec2 under = u_drone.xy - u_sun.xy * (agl / max(u_sun.z, 0.25));
    vec2 delta = abs(en - under);
    float soft = 0.009 + 0.041 * agl;
    float hull = length(delta * vec2(0.94, 1.21));
    float rotors = length(delta - 0.052);
    float body = 1.0 - smoothstep(0.028, 0.045 + soft, hull);
    float props = 1.0 - smoothstep(0.022, 0.038 + soft, rotors);
    float dark = (0.1 + 0.75 * sun) * exp(-agl / 4.5) * max(body, 0.85 * props);
    light *= 1.0 - dark;
  }
  if (u_walker.z > 0.5) {
    vec2 away = normalize(-u_sun.xy);
    vec2 to = en - u_walker.xy;
    float along = dot(to, away);
    float across = dot(to, vec2(-away.y, away.x));
    float d = length(vec2((along - 0.55) / 0.95, across / 0.30));
    light *= 1.0 - 0.5 * (1.0 - smoothstep(0.55, 1.15, d));
  }
  color = vec4(screen(fogged(albedo * light, v_world - u_eye)), 1.0);
}`,ir=`
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec2 a_part;
layout(location = 3) in vec4 i_stand; // east, north, base, height
layout(location = 4) in vec4 i_shape; // crown radius, trunk radius, turn, seed
uniform vec2 u_crown; // centre and half height, as fractions of the height
vec3 place(out mat2 turn) {
  float c = cos(i_shape.z);
  float s = sin(i_shape.z);
  turn = mat2(c, s, -s, c);
  float h = i_stand.w;
  vec3 local = a_part.x < 0.5
    ? vec3(a_pos.xy * max(i_shape.y, 0.08), a_pos.z * h)
    : vec3(a_pos.xy * i_shape.x, u_crown.x * h + a_pos.z * u_crown.y * h);
  // A tree's seed stays fixed through a change in mesh. Slightly bend each
  // fork and vary the lobes instead of repeating the same three-pronged oak.
  float phase = i_shape.w * 62.83;
  if (a_part.x < 0.5) {
    vec2 curve = vec2(sin(phase + local.z * 1.94), cos(phase + local.z * 2.45));
    float offAxis = smoothstep(1.1, 6.3, length(a_pos.xy));
    local.xy += curve * min(i_shape.y * 0.26, local.z * 0.046);
    local.xy *= 1.0 + offAxis * 0.125 * sin(phase * 2.12 + a_pos.y * 0.41);
    local.z += offAxis * 0.042 * h * cos(phase + a_pos.x * 0.43);
  } else {
    // Lopsided crowns, always inside the volume that the drone collides with.
    vec2 habit = vec2(sin(phase * 1.317), cos(phase * 0.541));
    float lobe = 0.5 + 0.5 * sin(phase + a_pos.x * 3.1 - a_pos.y * 1.7 + a_pos.z * 2.3);
    local.xy *= 1.0 - 0.11 * lobe - 0.05 * habit * a_pos.xy;
    local.xy += habit * i_shape.x * 0.05 * a_pos.z;
    local.z -= u_crown.y * h * 0.10 * lobe * a_pos.z;
  }
  return vec3(i_stand.xy + turn * local.xy, i_stand.z + local.z);
}
`,ar=`${z}${ir}
uniform float u_time;
${sn}
uniform mat4 u_vp;
uniform ivec2 u_sheet; // first quarter of the sheet of leaves, and how many
out vec3 v_world;
out vec3 v_normal;
out vec3 v_grown;
out vec2 v_leaf;
flat out float v_part;
out float v_open;
flat out float v_tone;
void main() {
  mat2 turn;
  v_world = place(turn);
  v_grown = v_world;
  if (a_part.x > 0.5) {
    // Leaf motion is rooted at the branches. Gusts travel downwind, not in unison.
    float pulse = sin(u_time * 2.7 - dot(v_world.xy, vec2(0.74, 0.32)) + i_shape.z);
    float flutter = sin(u_time * 7.5 + dot(v_world, vec3(3.1, 1.2, 1.44)));
    float loose = a_part.x > 1.5 ? 1.0 : 0.34;
    vec2 gust = breeze(i_stand.xy);
    v_world.xy += gust * loose * (0.008 + 0.007 * pulse + 0.0016 * flutter);
    v_world.z += length(gust) * 0.0025 * loose * pulse;
  }
  v_normal = vec3(turn * a_normal.xy, a_normal.z);
  v_part = a_part.x;
  v_open = a_part.y;
  int spray = gl_VertexID >> 2;
  int quarter = u_sheet.x + (spray + int(i_shape.w * 47.0)) % u_sheet.y;
  v_leaf = (vec2(gl_VertexID & 1, (gl_VertexID >> 1) & 1) + vec2(quarter & 1, quarter >> 1)) * 0.5;
  // No two trees are the same green, and no two sprays catch the same light.
  v_tone = (0.84 + 0.32 * fract(i_shape.w * 25.71)) * (0.84 + 0.32 * fract(float(spray) * 0.618));
  gl_Position = u_vp * vec4(v_world, 1.0);
}`,or=`
in vec3 v_world;
in vec3 v_normal;
in vec3 v_grown;
in vec2 v_leaf;
flat in float v_part;
in float v_open;
flat in float v_tone;
uniform vec3 u_heart;
uniform sampler2D u_detail;
uniform sampler2D u_leaves;
// Reflectance of bark, of a leaf or of the shade between two, and the relief of
// the bark. The gaps between leaves come out of the coverage.
vec4 surface(vec3 eye, inout float coverage) {
  float footprint = max(length(dFdx(v_world)), length(dFdy(v_world)));
  if (v_part < 0.5) {
    // Grey bark with split ridges, light lichen and darker, twisted fissures.
    float ring = dot(v_world.xy, vec2(0.68, 0.81));
    vec2 uv = vec2(ring + vnoise(v_world.xy * 5.0 + v_world.z * 0.58) * 0.072, v_world.z);
    float furrow = vnoise(uv * vec2(19.0, 3.7));
    float crack = vnoise(vec2(dot(v_world.xy, vec2(51.0, -41.0)) + furrow, v_world.z * 6.0));
    float lichen = smoothstep(0.72, 0.96, vnoise(uv * vec2(4.5, 3.1)) + crack * 0.11);
    float hair = vnoise(v_world.xy * vec2(117.0, 73.0) + v_world.z * 11.0 + crack) - 0.5;
    float grit = texture(u_detail, vec2(uv.x * 0.35, uv.y * 0.094)).a - 0.5;
    grit += 0.82 * hair * (1.0 - smoothstep(0.005, 0.028, footprint));
    float ridges = smoothstep(0.11, 0.37, furrow * 0.6 + crack * 0.4);
    // Small plates with a dark crack around each, until they are finer than a pixel.
    float plate = abs(vnoise(uv * vec2(41.0, 13.0) + 1.3 * crack) - 0.5) + abs(vnoise(uv.yx * vec2(17.0, 29.0) + 1.9 * furrow) - 0.5);
    float split = mix(0.80, 0.30 + 0.70 * smoothstep(0.03, 0.26, plate), 1.0 - smoothstep(0.006, 0.030, footprint));
    vec3 wood = mix(vec3(0.355, 0.315, 0.268), vec3(0.45, 0.445, 0.40), lichen);
    return vec4(linear(wood) * mix(0.2, 1.0, ridges) * split * (0.56 + 0.5 * furrow + 0.5 * crack + 0.68 * grit), crack - 0.5 + 0.8 * (split - 0.8));
  }
  if (v_part > 1.5) {
    vec4 spray = texture(u_leaves, v_leaf);
    vec3 face = cross(dFdx(v_world), dFdy(v_world));
    float front = abs(dot(face, eye)) / max(length(face), 1e-12);
    // The smaller copies of a spray are thinner: give it back its body far away.
    // Seen on edge a sheet must not leave a solid sliver against the sky.
    float body = spray.a * (1.0 + 0.1 * log2(max(1.0, footprint * 600.0))) * smoothstep(0.2, 0.5, front);
    if (body < 0.2) discard;
    coverage *= smoothstep(0.2, 0.62, body);
    return vec4(linear(spray.rgb / spray.a) * v_tone, 0.0);
  }
  // Between the masses there is more foliage in the shade, never a smooth ball.
  float inner = vnoise(v_grown.xy * 9.0 + v_grown.z * 7.0) * vnoise(v_grown.yx * 23.0 - v_grown.z * 19.0);
  return vec4(u_heart * (0.25 + 3.4 * inner), 0.0);
}
`,sr=`
float facing(vec3 n) { return clamp(0.22 + 0.78 * dot(n, u_sun), 0.0, 1.0); }
vec3 shine(vec3 n, float direct, float open) {
  vec3 ambient = mix(vec3(0.185, 0.165, 0.125), vec3(0.36, 0.45, 0.60), 0.5 + 0.5 * n.z);
  return ambient * open + SUNSHINE * 1.42 * direct * (0.35 + 0.65 * open);
}
`,cr=`${z}${B}${ln}${or}${sr}
out vec4 color;
uniform vec3 u_eye;
uniform vec4 u_fade; // swaps in between x and y metres, out between z and w
void main() {
  float dist = length(v_world.xy - u_eye.xy);
  // Overlap the two LODs through the middle of the band. Multisample coverage
  // smooths silhouettes without a screen-space checkerboard that crawls in flight.
  float coverage = 1.0 - smoothstep(mix(u_fade.z, u_fade.w, 0.47), u_fade.w, dist);
  if (u_fade.y > u_fade.x) coverage *= smoothstep(u_fade.x, mix(u_fade.x, u_fade.y, 0.53), dist);
  if (coverage <= 0.0) discard;
  vec3 n = normalize(v_normal);
  vec3 eye = normalize(u_eye - v_world);
  vec4 made = surface(eye, coverage);
  float ndl = v_part < 0.5 ? max(dot(n, u_sun) + 0.27 * made.a, 0.0) : facing(n);
  float sun = lit(v_world, 0.0024);
  vec3 light = shine(n, ndl * sun, v_open);
  // Light through the leaves when looking towards the sun.
  if (v_part > 1.5) light += vec3(0.62, 0.66, 0.16) * pow(max(dot(-u_sun, eye), 0.0), 3.0) * sun * v_open;
  color = vec4(screen(fogged(made.rgb * light, v_world - u_eye)), coverage);
}`,lr=`${z}${B}${or}
layout(location = 0) out vec4 o_tint;
layout(location = 1) out vec4 o_face;
void main() {
  float coverage = 1.0;
  vec4 made = surface(vec3(0.0, -1.0, 0.0), coverage);
  if (coverage < 0.5) discard;
  vec3 n = normalize(v_normal);
  o_tint = vec4(pow(made.rgb, vec3(1.0 / 2.2)), 1.0);
  o_face = vec4(0.5 + 0.5 * n.x, 0.5 + 0.5 * n.z, v_open, 1.0);
}`,ur=`${z}
layout(location = 0) in vec4 i_stand; // east, north, base, height
layout(location = 1) in vec4 i_shape; // crown radius, kind (and 4 if it never has a mesh), turn, seed
uniform mat4 u_vp;
uniform vec3 u_eye;
uniform vec2 u_swap;
out vec3 v_world;
out vec2 v_at;
flat out vec3 v_right;
flat out vec3 v_up;
flat out vec3 v_back;
flat out vec2 v_look; // its own shade of green, and how much of it the mesh has left
void main() {
  float seen = i_shape.y > 3.5 ? 1.0
    : smoothstep(u_swap.x, mix(u_swap.x, u_swap.y, 0.53), distance(i_stand.xy, u_eye.xy));
  if (seen <= 0.0) {
    gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
    return;
  }
  vec2 q = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  vec3 centre = i_stand.xyz + vec3(0.0, 0.0, 0.5 * i_stand.w);
  vec3 look = normalize(centre - u_eye);
  v_right = normalize(vec3(look.y, -look.x, 0.0));
  v_up = cross(v_right, look);
  v_world = centre + v_right * ((2.0 * q.x - 1.0) * ${R[0]} * i_shape.x) + v_up * ((2.0 * q.y - 1.0) * ${R[1]} * i_stand.w);
  gl_Position = u_vp * vec4(v_world, 1.0);
  // Four portraits of each kind, and the same four in a mirror.
  float side = fract(i_shape.w * 8.0) < 0.5 ? 1.0 : -1.0;
  v_at = (vec2(floor(i_shape.w * 4.0), mod(i_shape.y, 4.0)) + vec2(0.5 + side * (q.x - 0.5), q.y)) / vec2(4.0, 3.0);
  v_right *= side;
  v_back = -look;
  v_look = vec2(0.80 + 0.40 * fract(i_shape.w * 25.71), seen);
}`,dr=`${z}${B}${sr}
in vec3 v_world;
in vec2 v_at;
flat in vec3 v_right;
flat in vec3 v_up;
flat in vec3 v_back;
flat in vec2 v_look;
uniform sampler2D u_tint;
uniform sampler2D u_face;
uniform vec3 u_eye;
out vec4 color;
void main() {
  vec4 tint = texture(u_tint, v_at);
  if (tint.a < 0.1) discard;
  vec3 face = texture(u_face, v_at).rgb / tint.a;
  vec2 lean = 2.0 * face.xy - 1.0;
  vec3 n = normalize(v_right * lean.x + v_up * lean.y + v_back * sqrt(max(0.05, 1.0 - dot(lean, lean))));
  // No shadow map out here: a crown shades its own far side.
  float sun = facing(n) * smoothstep(-0.35, 0.45, dot(n, u_sun));
  color = vec4(screen(fogged(linear(tint.rgb / tint.a) * v_look.x * shine(n, sun, face.b), v_world - u_eye)),
    smoothstep(0.1, 0.55, tint.a) * v_look.y);
}`,ei=`${z}${ir}
uniform mat4 u_vp;
out vec3 v_world;
out vec2 v_corner;
flat out float v_part;
void main() {
  mat2 turn;
  v_world = place(turn);
  v_corner = vec2(gl_VertexID & 1, (gl_VertexID >> 1) & 1) * 2.0 - 1.0;
  v_part = a_part.x;
  gl_Position = u_vp * vec4(v_world, 1.0);
}`,ti=`${z}${B}
in vec3 v_world;
in vec2 v_corner;
flat in float v_part;
void main() {
  // Shafts of light break up solid shadows on dusty ground.
  // The heart of a holm oak lets none through: only its rim is dappled.
  if (v_part > 1.5 && (length(v_corner) > 0.73 || vnoise(v_world.xy * 2.5 + v_world.z) < 0.32)) discard;
}`,ni=`${z}${B}${sn}${cn}${ln}${tr}
uniform mat4 u_vp;
uniform vec3 u_eye;
uniform vec3 u_drone;
uniform vec2 u_origin;
uniform float u_step;
uniform int u_side;
out vec3 v_col;
out vec2 v_uv;
void main() {
  vec2 cell = u_origin + (vec2(gl_InstanceID % u_side, gl_InstanceID / u_side) - float(u_side) * 0.5) * u_step;
  vec2 seed = floor(cell / u_step + 0.5);
  float a = hash21(seed);
  float b = hash21(seed + 17.0);
  vec2 en = cell + (vec2(a, b) - 0.5) * u_step * 0.76;
  float z = height(en);
  vec3 ground = photo(en);
  float dist = length(vec3(en, z) - u_eye);
  float reach = float(u_side) * 0.49 * u_step;
  float clump = vnoise(en * 0.62);
  float density = 1.0 - smoothstep(0.53, 0.75, ground.g);
  float grow = (1.0 - smoothstep(reach * 0.67, reach, dist))
    * smoothstep(2.31, 2.7, length(en))
    * smoothstep(1.18, 2.1, track(en))
    * smoothstep(0.08, 0.48, hash21(seed + 8.0) + clump * 0.96 + density * 0.64 - 0.69);
  int blade = gl_VertexID / 6;
  int corner = int[6](0, 1, 2, 2, 1, 3)[gl_VertexID % 6];
  vec2 q = vec2(corner & 1, (corner >> 1) & 1);
  float turn = a * 6.28 + float(blade) * 1.57;
  vec2 side = vec2(cos(turn), sin(turn));
  float kind = floor(hash21(seed + 2.53) * 4.0);
  // From straight above two crossed sheets are a cross, and the ground already shows the grass.
  grow *= 1.0 - smoothstep(0.80, 0.97, (u_eye.z - z) / dist);
  float tall = u_step * (0.24 + 0.40 * b * b) * grow * (0.54 + 0.83 * clump) * (kind == 2.0 ? 1.35 : 1.0);
  vec3 p = vec3(en + side * (q.x - 0.5) * tall * 2.1, z + tall * (q.y - 0.05));
  // Match the simulated WSW gusts. Local wind also bends the tallest stems.
  float wave = sin(3.13 * u_time - dot(en, vec2(1.12, 0.43)) + clump);
  vec2 gust = breeze(en) * (0.067 + 0.041 * wave);
  vec2 delta = en - u_drone.xy;
  float wash = 1.0 - smoothstep(0.07, 0.72, length(vec3(delta, 0.72 * (u_drone.z - z))));
  p.xy += q.y * tall * (gust + wash * delta * 2.6);
  p.z -= q.y * tall * wash * 0.45;
  v_uv = (vec2(q.x, 1.0 - q.y) * 0.98 + vec2(kind + 0.01, 0.01)) * vec2(0.25, 1.0);
  float sun = u_sun.z * lit(vec3(en, z + 0.12), 0.0014);
  float shade = canopy(en);
  vec3 light = SKYLIGHT * (1.0 - 0.56 * shade) + SUNSHINE * 0.92 * sun;
  // The foot of a tuft takes the light of the ground it grows from.
  v_col = light * (0.62 + 0.62 * q.y) * (0.82 + 0.38 * a);
  gl_Position = u_vp * vec4(p, 1.0);
}`,ri=`${z}${B}
uniform sampler2D u_sprays;
in vec3 v_col;
in vec2 v_uv;
out vec4 color;
void main() {
  vec4 blade = texture(u_sprays, v_uv);
  if (blade.a < 0.08) discard;
  vec3 rgb = linear(blade.rgb / blade.a) * v_col;
  color = vec4(screen(rgb), smoothstep(0.08, 0.84, blade.a));
}`,ii=`${z}
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_col;
uniform mat4 u_vp;
out vec3 v_col;
out vec3 v_world;
void main() {
  v_col = a_col;
  v_world = a_pos;
  gl_Position = u_vp * vec4(a_pos, 1.0);
}`,ai=`${z}${B}
in vec3 v_col;
in vec3 v_world;
uniform vec3 u_eye;
out vec4 color;
void main() { color = vec4(screen(fogged(linear(v_col) * 1.15, v_world - u_eye)), 1.0); }`,oi=`${z}
uniform sampler2D u_picture;
uniform vec4 u_lens; // tangent of half the view drawn, width over height, bend of the glass, side up
`,si=`${oi}
uniform vec3 u_sun; // to the right, up and ahead of the lens
out vec2 v_at;
flat out vec3 v_glare; // where the sun falls, and how much of it gets past the trees
void main() {
  v_at = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
  gl_Position = vec4(v_at.x, v_at.y * u_lens.w, 0.0, 1.0);
  v_at.y /= u_lens.y;
  v_glare = vec3(u_sun.xy / (max(u_sun.z, 0.05) * u_lens.x), 0.0);
  if (u_sun.z <= 0.05) return;
  for (int i = 0; i < 9; i++) {
    vec2 p = v_glare.xy + 0.018 * vec2(i % 3 - 1, i / 3 - 1);
    vec3 c = textureLod(u_picture, clamp(vec2(p.x, p.y * u_lens.y) * 0.5 + 0.5, 0.003, 0.997), 0.0).rgb;
    v_glare.z += smoothstep(0.84, 0.97, min(c.r, min(c.g, c.b))) / 9.0;
  }
}`,ci=`${oi}
uniform mat3 u_was; // from this view to the one before
uniform float u_shutter; // how much of the time between both the exposure takes
uniform vec4 u_chip; // sharpening, colour fringes, dark corners and grain
uniform float u_time;
in vec2 v_at;
flat in vec3 v_glare;
out vec4 color;
vec3 at(vec2 p) { return textureLod(u_picture, vec2(p.x, p.y * u_lens.y) * 0.5 + 0.5, 0.0).rgb; }
void main() {
  float r2 = dot(v_at, v_at);
  float corner = 1.0 + 1.0 / (u_lens.y * u_lens.y);
  // Corner on corner: the middle is magnified and the edges, squeezed.
  vec2 p = v_at * (1.0 + u_lens.z * r2) / (1.0 + u_lens.z * corner);
  float dot1 = 2.0 / float(textureSize(u_picture, 0).x);
  vec3 middle = at(p);
  vec3 c = middle;
  vec3 before = u_was * vec3(p * u_lens.x, 1.0);
  vec2 run = u_shutter * (before.xy / (max(before.z, 0.1) * u_lens.x) - p);
  float smear = length(run) / dot1;
  if (smear > 1.0) {
    c = vec3(0.0);
    for (int i = 0; i < 8; i++) c += at(p + run * ((float(i) + 0.5) / 8.0 - 0.5));
    c /= 8.0;
  } else if (u_chip.x > 0.0) {
    vec3 around = at(p + vec2(dot1, 0.0)) + at(p - vec2(dot1, 0.0)) + at(p + vec2(0.0, dot1)) + at(p - vec2(0.0, dot1));
    c += u_chip.x * (1.0 - smear) * (c - 0.25 * around);
  }
  // A smeared picture has no edges left to fringe.
  float edges = 1.0 - smoothstep(0.5, 2.5, smear);
  if (u_chip.y * edges > 0.0) {
    vec2 fringe = p * r2 * u_chip.y;
    c.r += edges * (at(p + fringe).r - middle.r);
    c.b += edges * (at(p - fringe).b - middle.b);
  }
  // The sun in the glass veils what is near it.
  float away = length(p - v_glare.xy);
  c = 1.0 - (1.0 - clamp(c, 0.0, 1.0))
    * (1.0 - v_glare.z * (0.40 * exp(-5.5 * away) + 0.13 * exp(-1.3 * away)) * vec3(1.0, 0.95, 0.86));
  c = mix(c, c * c * (3.0 - 2.0 * c), 0.24);
  float grey = dot(c, vec3(0.2126, 0.7152, 0.0722));
  c = mix(vec3(grey), c, 1.10) * (1.0 - u_chip.z * (r2 * r2) / (corner * corner));
  // Also keeps the sky free of bands.
  vec3 seed = fract(vec3(gl_FragCoord.xyx) * 0.1031 + fract(u_time * 7.13) * 3.7);
  seed += dot(seed, seed.yzx + 33.33);
  color = vec4(c + (fract((seed.x + seed.y) * seed.z) - 0.5) * u_chip.w * (1.0 - 0.6 * grey), 1.0);
}`,V={sky:[dn,er],terrain:[nr,rr],tree:[ar,cr],portrait:[ar,lr],far:[ur,dr],shadow:[ei,ti],grass:[ni,ri],walker:[ii,ai],lens:[si,ci]},li=[`${z}
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec3 a_colour;
layout(location = 3) in float a_finish;
layout(location = 4) in vec2 a_disc;
uniform mat4 u_vp;
uniform mat3 u_body;
uniform vec3 u_centre;
uniform bool u_whoop;
uniform vec2 u_lens;
out vec3 v_world;
out vec3 v_normal;
out vec3 v_colour;
flat out int v_finish;
out vec2 v_disc;
out vec3 v_local;
void main() {
  vec3 p = a_pos;
  vec3 n = a_normal;
  v_finish = int(a_finish);
  v_disc = a_disc;
  if (v_finish >= 10) {
    // The pilot sees the gimbal follow the onboard lens, even during a lean.
    vec2 pivot = u_whoop ? vec2(0.015, 0.011) : vec2(0.045, 0.0);
    mat2 tilt = mat2(u_lens.x, u_lens.y, -u_lens.y, u_lens.x);
    v_disc = (p.xz - vec2(0.0, pivot.y)) / (u_whoop ? 0.0043 : 0.0066);
    p.yz = pivot + tilt * (p.yz - pivot);
    n.yz = tilt * n.yz;
    v_finish -= 10;
  }
  v_world = u_centre + u_body * p;
  v_normal = u_body * n;
  v_colour = a_colour;
  v_local = p;
  gl_Position = u_vp * vec4(v_world, 1.0);
}`,`${z}${B}${ln}
in vec3 v_world;
in vec3 v_normal;
in vec3 v_colour;
flat in int v_finish;
in vec2 v_disc;
in vec3 v_local;
uniform vec3 u_eye;
uniform bool u_indoor;
uniform bool u_whoop;
uniform vec4 u_hz;
uniform vec4 u_turns;
out vec4 color;

// Integrated coverage of a periodic train of blades. A slowly turning prop has
// crisp swept tips. At speed the same area is spread over the camera exposure.
float sweep(float x, float width) {
  return floor(x) * width + min(fract(x), width);
}
float propeller(int i, float r) {
  float blades = u_whoop ? 3.0 : 2.0;
  float spin = (i == 0 || i == 3) ? -1.0 : 1.0;
  float turns = atan(v_disc.y, v_disc.x) / 6.2831853 - u_turns[i] + spin * r * r * 0.039;
  float chord = (0.117 + 0.11 * sin(3.14159 * r)) * (1.0 - 0.48 * smoothstep(0.82, 1.0, r));
  float width = clamp(blades * chord / (6.2831853 * max(0.21, r)), 0.033, 0.54);
  float aa = clamp(fwidth(r), 0.001, 0.2);
  float span = min(1.0, max(aa * blades / (6.2831853 * max(0.21, r)), u_hz[i] * blades / 160.0));
  float t = turns * blades + 0.5 * (width - span);
  float opacity = (sweep(t + span, width) - sweep(t, width)) / span;
  return opacity * smoothstep(0.08, 0.22, r) * (1.0 - smoothstep(1.0 - aa, 1.0, r));
}

void main() {
  vec3 n = normalize(v_normal);
  vec3 eye = normalize(u_eye - v_world);
  vec3 tint = v_colour;
  float alpha = 1.0;
  if (v_finish >= 4 && v_finish < 8) {
    float r = length(v_disc);
    if (r < 0.075) discard;
    alpha = propeller(v_finish - 4, r);
    if (alpha < 0.004) discard;
    if (dot(n, eye) < 0.0) n = -n;
    if (r > 0.86 && r < 0.95) tint = u_whoop ? vec3(1.0, 0.39, 0.07) : vec3(0.93, 0.91, 0.76);
  }

  if (v_finish == 8) {
    // A recessed mould seam and the darker lower edge of the canopy.
    float aa = clamp(fwidth(v_local.z), 0.0001, 0.0025);
    float seam = 1.0 - smoothstep(0.00019, 0.00049 + aa, abs(v_local.z - 0.0048));
    tint *= (0.74 + 0.26 * smoothstep(0.003, 0.011, v_local.z)) * (1.0 - 0.42 * seam);
  }
  float sky = clamp(0.5 + n.z * 0.5, 0.0, 1.0);
  float visibility;
  vec3 ambient;
  if (u_indoor) {
    vec3 uv = (u_light * vec4(v_world, 1.0)).xyz * 0.5 + 0.5;
    visibility = texture(u_shadow, uv);
    ambient = mix(vec3(0.36, 0.34, 0.30), vec3(0.95, 1.02, 1.05), sky);
    ambient += max(0.0, -n.x) * vec3(0.23, 0.34, 0.44);
  } else {
    visibility = lit(v_world, 0.002);
    ambient = mix(vec3(0.43, 0.34, 0.26), vec3(0.56, 0.73, 1.02), sky);
    ambient *= 1.0 - 0.17 * canopy(v_world.xy);
  }
  float diffuse = max(dot(n, u_sun), 0.0) * visibility;
  vec3 key = u_indoor ? vec3(3.17, 2.4, 1.6) : vec3(1.56, 1.26, 0.89);
  float occlusion = 0.72 + 0.28 * smoothstep(0.0, 0.013, abs(v_local.z));
  vec3 col = linear(tint) * (ambient + diffuse * key * 0.78) * occlusion;
  float specular = v_finish == 1 ? 0.46 : 0.14;
  vec3 reflection = reflect(-eye, n);
  float rim = pow(1.0 - clamp(dot(n, eye), 0.0, 1.0), 4.0);
  float glint = pow(max(dot(reflection, u_sun), 0.0), v_finish == 1 ? 52.0 : 25.0);
  col += specular * (glint * visibility * key + rim * vec3(0.31, 0.37, 0.47));
  if (v_finish == 2) {
    float window = smoothstep(0.20, 0.27, reflection.z) * (1.0 - smoothstep(0.29, 0.37, reflection.z));
    float glint_ = 1.0 - smoothstep(0.02, 0.21, length(v_disc - vec2(-0.3, 0.36)));
    float iris = smoothstep(0.21, 0.65, length(v_disc));
    col *= 0.34 + 0.66 * iris;
    col += vec3(0.15, 0.43, 0.72) * (0.045 + 0.25 * window + 0.29 * rim) + vec3(1.0,1.05,1.07) * glint_;
  }
  vec2 marker = u_whoop ? vec2(0.0265, 0.0503) : vec2(0.0335, 0.0647);
  float nearLed = length(vec3(abs(v_local.xy) - marker, v_local.z - 0.00065));
  vec3 led = v_local.y > 0.0 ? vec3(0.56, 1.0, 0.94) : vec3(1.0, 0.024, 0.009);
  col += led * (1.0 - smoothstep(0.001, 0.008, nearLed)) * 0.46;
  if (v_finish == 3) col = linear(tint) * 3.75 + vec3(0.1, 0.012, 0.006);
  if (!u_indoor) col = fogged(col, v_world - u_eye);
  color = vec4(screen(col), alpha);
}`],ui=850,di=12,ea=14,ta=.13,na=108,ra=82;function ia(e,t,n,r,i,a=26e3){let[o=0,s=0,c=1,l=1]=r,u=1/(t*c),d=aa(e,t,n),f=Array.from({length:256},()=>[]),p=[];for(let e=1;e<n-1;e++)for(let n=1;n<t-1;n++){let r=e*t+n,i=d[r];i<=0||(i>d[r-t-1]&&i>d[r-t]&&i>d[r-t+1]&&i>d[r-1]&&i>=d[r+1]&&i>=d[r+t-1]&&i>=d[r+t]&&i>=d[r+t+1]?f[Math.min(255,i/9|0)]?.push(r):n%3==0&&e%3==0&&p.push(r))}let m=Math.ceil(t*u/7)+2,h=new Int32Array(m*(Math.ceil(n/(t*l*7))+2)).fill(-1),g=[],_=[],v=[],y=(e,t)=>{let n=1;for(;n<7&&d[e+n*t]>0;)n++;return n-1},b=e=>{let r=e%t,a=(e-r)/t;if(Math.hypot(((r+.5)/t-o)/c,(s-(a+.5)/n)/l)>ui)return;r+=y(e,1)-y(e,-1)>>1,a+=y(e,t)-y(e,-t)>>1;let d=a*t+r,f=((r+.5)/t-o)/c,p=(s-(a+.5)/n)/l;if(f>i.west&&f<i.east&&p>i.south&&p<i.north)return;let b=y(d,1)+y(d,-1)+1,x=y(d,t)+y(d,-t)+1,S=(y(d,t+1)+y(d,-t-1)+1)*Math.SQRT2,C=(y(d,t-1)+y(d,1-t)+1)*Math.SQRT2,w=Math.min(5,Math.max(1.3,(Math.min(b,x,S,C)+Math.min(Math.max(b,x),Math.max(S,C),Math.max(Math.min(b,x),Math.min(S,C))))/4*u)),T=Math.floor(r*u/7)+1,E=Math.floor(a/(t*l)/7)+1;for(let e=E-1;e<=E+1;e++)for(let t=T-1;t<=T+1;t++)for(let n=h[e*m+t];n>=0;n=g[n/4]){let e=(w+_[n+2])*(2/3);if((f-_[n])**2+(p-_[n+1])**2<e*e)return}g.push(h[E*m+T]),h[E*m+T]=_.length,v.push(_.length),_.push(f,p,w,(Math.imul(r,0x9e3779b1)^Math.imul(a+1,0x85ebca6b))>>>8)};for(let e=255;e>=0;e--)for(let t of f[e])b(t);for(let e of p)b(e);let x=e=>_[e]**2+_[e+1]**2;v.sort((e,t)=>x(e)-x(t));let S=Math.min(a,v.length),C=new Float32Array(S*4);for(let e=0;e<S;e++){let t=v[e];C.set([_[t],_[t+1],_[t+2],_[t+3]/2**24],e*4)}return C}function aa(e,t,n){let r=new Uint8Array(t*n);for(let t=0;t<r.length;t++)r[t]=77*e[t*4]+150*e[t*4+1]+29*e[t*4+2]>>8;let i=new Int16Array(t*n),a=new Int32Array(t);for(let e=-12;e<n;e++){let s=e+di,c=e-di-1;if(s<n&&o(s,1),c>=0&&o(c,-1),e<0)continue;let l=Math.min(n-1,s)-Math.max(0,e-di)+1,u=0,d=0,f=0;for(let n=-12;n<t;n++){if(n+di<t&&(u+=a[n+di],d++,f=1/(d*l)),n-di-1>=0&&(u-=a[n-di-1],d--,f=1/(d*l)),n<0)continue;let o=u*f,s=e*t+n;i[s]=Math.max(Math.min(na,o-Math.max(ea,o*ta)),ra)-r[s]}}function o(e,n){for(let i=0;i<t;i++)a[i]=a[i]+n*r[e*t+i]}let s=new Int16Array(t*n);for(let e=1;e<s.length-1;e++)s[e]=i[e-1]+i[e]+i[e+1];let c=new Int16Array(t*n);for(let e=t+1;e<c.length-t-1;e++)c[e]=s[e-t]+s[e]+s[e+t];return c}var oa=[{tall:1.5,floor:-.66,clumps:[36,17],sprays:[34,15],size:[.1,.17]},{tall:2.15,floor:-.4,clumps:[28,13],sprays:[30,13],size:[.1,.18]},{tall:2.4,floor:-.9,clumps:[15,6],sprays:[22,10],size:[.15,.27]}];function sa(e,t){let n=oa[e],r=L(294+e),i=[],a=[],o=(e,n)=>{let o=t?la(e):e,s=i.length/8;for(let[e,[c,l,u,d]]of o.entries()){let f=o[Math.max(0,e-1)],p=o[Math.min(o.length-1,e+1)],m=y([p[0]-f[0],p[1]-f[1],(p[2]-f[2])*25]),h=y(b(m,[1,0,0])),g=b(m,h);for(let o=0;o<n;o++){let f=2*Math.PI*o/n+(t?.043:.13)*e,p=[0,0,0];for(let e of[0,1,2])p[e]=Math.cos(f)*h[e]+Math.sin(f)*g[e];let m=d*(.92+.15*r()),_=.56+.24*Math.min(1,Math.max(0,u*8))+.09*p[2];if(i.push(c+m*p[0],l+m*p[1],u+m*p[2]/25,...p,0,_),!e)continue;let v=s+e*n+o,y=s+e*n+(o+1)%n;a.push(v-n,y-n,y,y,v,v-n)}}};ca(n,+!t,i,a,r);let s=L(911+e);return e===0&&da(o,s,t),e===1&&ua(o,s,t),{verts:new Float32Array(i),indices:new Uint32Array(a)}}function ca(e,t,n,r,i){let{tall:a,floor:o}=e,s=e.clumps[t],c=e.sprays[t],l=e.size[t],u=()=>[i()*2-1,i()*2-1,i()*2-1],d=e=>Math.max(e,o+.09*(e-o));for(let e=0;e<s;e++){let f=1-(1-o)*(e+.4)/s,p=e*2.399963+i()*.7,m=Math.sqrt(1-f*f),h=[m*Math.cos(p),m*Math.sin(p),f],g=(.29+.1*i())*(t?1.25:1),_=.93+.07*i(),v=[h[0]*(_-g),h[1]*(_-g),h[2]*Math.max(.1,_-g*Math.min(a,1.5))],x=y(b(h,[.31,.17,.94])),S=b(x,h);for(let e=0;e<c;e++){let t=1-1.22*(e+.5)/c,s=Math.sqrt(1-t*t),f=e*2.399963+p,[m,_]=[s*Math.cos(f),s*Math.sin(f)],C=[0,0,0];for(let e of[0,1,2])C[e]=h[e]*t+x[e]*m+S[e]*_;let w=g*(.84+.24*i()),T=[v[0]+C[0]*w,v[1]+C[1]*w,d(v[2]+C[2]*w*Math.min(a,1.5))],E=u(),ee=y([C[0]+.95*E[0],C[1]+.95*E[1],C[2]+.95*E[2]]),te=y(b(ee,u())),ne=b(te,ee),re=y([T[0],T[1],T[2]*a]),ie=y([C[0]*.56+re[0]*.44,C[1]*.56+re[1]*.44,C[2]*.56+re[2]*.44+.1]),ae=(.42+.58*Math.min(1,Math.max(0,(T[2]-o)/(.86-o))))*(.46+.54*Math.min(1,Math.max(0,.25+t))),D=l*(.82+.36*i()),O=n.length/8;for(let[e,t]of[[-1,-1],[1,-1],[-1,1],[1,1]]){let r=n=>(te[n]*e+ne[n]*t)*D;n.push(T[0]+r(0),T[1]+r(1),T[2]+r(2)*Math.min(a,1.5),...ie,2,ae)}r.push(O,O+1,O+3,O,O+3,O+2)}}let[f,p]=t?[4,8]:[7,12],m=n.length/8;for(let e=0;e<=f;e++){let t=Math.PI*e/f;for(let i=0;i<=p;i++){let a=2*Math.PI*i/p,s=[Math.sin(t)*Math.cos(a),Math.sin(t)*Math.sin(a),Math.cos(t)],c=.68+.08*Math.sin(3*a+2.1*t)*Math.sin(t),l=Math.max(s[2]*c,o*(.45+.2*Math.sin(2*a+1)));if(n.push(s[0]*c,s[1]*c,l,...s,1,.24+.16*(s[2]+1)),e===f||i===p)continue;let u=m+e*(p+1)+i,d=u+p+1;r.push(u,d,u+1,u+1,d,d+1)}}}function la(e){let t=[];for(let n=0;n<e.length-1;n++){let[r,i,a,o]=[n-1,n,n+1,n+2].map(t=>e[Math.min(Math.max(t,0),e.length-1)]);for(let e of[0,1/3,2/3])t.push([0,1,2,3].map(t=>{let[n,s,c,l]=[r,i,a,o].map(e=>e[t]);return s+.5*e*(c-n+e*(2*n-5*s+4*c-l+e*(3*(s-c)+l-n)))}))}return t.push(e.at(-1)),t}function ua(e,t,n){let r=[[0,0,-.04,1.34],[0,0,.02,1.1],[.09,0,.1,.97],[-.08,.03,.28,.9],[.1,.12,.44,.78],[-.12,0,.53,.71],[.18,.15,.62,.62],[-.02,.26,.74,.43],[.8,.1,.86,.17]];e(n?r:r.filter((e,t)=>t%3==0||t===7),n?10:5);for(let r=0;r<14;r++){let i=r*2.4,a=Math.cos(i),o=Math.sin(i);if(r<7){let i=.18+.047*r,s=1.05+t()*1.46;if(!n)continue;e([[0,0,i,.23],[a,o,i+.012,.19],[a*s,o*s,i+.007+.024*t(),.07]],4)}else{let t=.48+.026*(r-7),i=[a*3.4,o*3.4,t+.08,.26];if(!n){e([[0,0,t,.42],i,[6.9*a,6.9*o,.69,.21]],3);continue}e([[0,0,t,.42],[a*1.8,o*1.8,t+.064,.34],i,[6.9*a,6.9*o,.69,.21],[10*a,10*o,.78,.06]],5),e([i,[a*5+o*2,o*5-a*2,.68,.15],[a*7+o*4,o*7-a*4,.79,.05]],4)}}}function da(e,t,n){let r=[[0,0,-.035,1.6],[0,0,.018,1.23],[.1,0,.07,1.02],[-.06,.02,.13,.89],[.13,-.06,.185,.95],[.16,.05,.235,.74],[.71,.26,.31,.48],[.47,.33,.45,.4],[1.5,0,.68,.1]];e(n?r:r.filter((e,t)=>t%2==0),n?14:5);for(let t=0;n&&t<7;t++){let n=t*.898+.34,r=Math.cos(n),i=Math.sin(n);e([[r*.7,i*.7,.066,.34],[r*1.25,i*1.25,.012,.33],[r*2.6,i*2.6,-.021,.05]],5)}let i=Array.from({length:5},()=>[t(),t()]);for(let[r,[a,o]]of i.entries()){let i=r*1.257+.37*a,s=Math.cos(i),c=Math.sin(i),l=.155+.019*r,u=(e,t,n,r)=>[e*s+t*c,e*c-t*s,n,r],d=.4+o*.5,f=u(3.2,d,l+.13,.34),p=[u(0,0,l,.58),u(1.3,.23,l+.035,.52),u(2.5,.22,l+.07,.37),f,u(5.1,.78,.425,.25),u(6.7,.6,.51,.17),u(9.5,-.13,.62,.04)];if(e(n?p:p.filter((e,t)=>t%3!=1),n?7:4),n)for(let n of[-1,1]){let r=u(5.4,n*2.23,.392+.038*t(),.14);e([[f[0],f[1],f[2],.23],u(4.5,d+n*1.2,.368,.21),r,u(7.5,n*3.5,.49,.09),u(8.9,n*5.2,.58,.025)],5),e([r,u(7.9,n*1.8,.403+.042*t(),.075),u(10.4,n*2.7,.48+.04*t(),.015)],4)}}}var eo=8,to=1024;function no([e,t,n,r],i,a){let o=E(i,e,t),s=Math.sin(n),c=Math.cos(n),l=(n,r,i)=>[e+n*c+r*s,t-n*s+r*c,o+i],u=[],d=[],f=(e,t)=>{t.forEach(([n,r,i,o,s],c)=>{let f=u.length/6;for(let d=0;d<eo;d++){let f=2*Math.PI*d/eo,p=Math.cos(f),m=Math.sin(f),h=c+1===t.length?1.18:.67+.35*Math.max(0,p*a[0]+m*a[1])+.055*c;u.push(...l(n+p*o,r+m*s,i),...e.map(e=>Math.min(1,e*h/255)))}if(c!==0)for(let e=0;e<eo;e++){let t=f+e,n=f+(e+1)%eo;d.push(t-eo,n-eo,n,t-eo,n,t)}})},p=r,m=.032*Math.sin(2*Math.PI*p),h=.91-.026*Math.cos(4*Math.PI*p),g=[242,128,27],_=[37,62,65];for(let e of[-1,1]){let t=(p+(e>0?.5:0))%1,n=Math.PI*Math.max(0,(t-.57)/.43),r=t<.57?.383-1.344*t:-.383*Math.cos(n),a=e*.105,[s,c]=l(a,r,0),u=E(i,s,c)-o+Math.sin(n)*.13,d=h-u-.08,_=Math.max(Math.hypot(d,r),.01),v=Math.sqrt(Math.max(0,.46**2-.25*_*_))/_,y=[a,.5*r+v*d,h-.5*d+v*r];f([74,47,30],[[a,r+.055,u,.066,.139],[a,r+.055,u+.055,.072,.14],[a,r,u+.14,.061,.071]]),f([40,47,55],[[a,r,u+.106,.063,.075],[a,y[1],y[2],.081,.086],[a+m,0,h,.098,.116]]);let b=e*.22+m,x=-r*.49,S=.053-r*.085,C=[b+.04*e,-r*.85+.08,h-.064+.34*r*r];f([187,125,86],[[C[0],C[1]+.025,C[2]-.09,.046,.05],[C[0],C[1],C[2]+.026,.047,.055]]),f(g,[[C[0],C[1],C[2],.057,.065],[b+.045*e,x,h+.19,.07,.08],[b,S,h+.49,.087,.092],[b,S,h+.56,0,0]])}f(g,[[m,0,h-.04,.204,.148],[m,.012,h+.12,.18,.14],[m,.054,h+.455,.234,.163],[m,.07,h+.557,.185,.133],[m,.07,h+.588,0,0]]),f([69,44,31],[[m,.078,h+.545,.078,.065],[m,.092,h+.65,.106,.109],[m,.095,h+.764,.099,.098]]),f([255,177,49],[[m,.083,h+.707,.118,.117],[m,.083,h+.761,.113,.115],[m,.09,h+.82,.074,.072],[m,.09,h+.844,0,0]]),f([201,88,23],[[m,.08,h+.706,.121,.123],[m,.08,h+.738,.122,.122]]),f([226,102,17],[[m,0,h+.51,.14,.142],[m,0,h+.592,.147,.133],[m,.032,h+.611,.105,.09]]);for(let e of[-1,1])f(_,[[m+e*.126,-.083,h+.373,.028,.039],[m+e*.163,-.054,h+.502,.027,.041],[m+e*.15,.02,h+.565,.023,.04]]);return f(_,[[m,-.149,h+.035,.134,.096],[m,-.141,h+.189,.163,.113],[m,-.099,h+.482,.152,.119],[m,-.09,h+.545,.108,.092],[m,-.09,h+.562,0,0]]),f([64,97,96],[[m,-.244,h+.086,.119,.024],[m,-.232,h+.281,.124,.047],[m,-.225,h+.314,0,0]]),f([216,197,135],[[m,-.208,h+.365,.097,.027],[m,-.204,h+.39,.097,.027]]),{vertices:new Float32Array(u),indices:new Uint16Array(d)}}var ro=[-.902,-.216,.374],io=[9.6,[0,4,2]],ao=1024,oo=13;function so(e){let t=[],n=[],r=[],i=0,a=0,o=0,s=[];for(let c of e){c[6]===8&&c[3]<0&&s.push(c[1],c[2],c[4],c[5]);for(let s of[0,1,2]){let l=+(s===0),u=s===2?1:2,d=c[l+3]-c[l],f=c[u+3]-c[u],p=Math.max(2,Math.ceil(d*oo)+1),m=Math.max(2,Math.ceil(f*oo)+1);for(let h of[-1,1]){let g=c[s+(h>0?3:0)];for(i+p>ao&&(i=0,a=o),o=Math.max(o,a+m);r.length<o;)r.push(new Uint8Array(ao));let _=[];for(let t of e){if(t===c||t[6]===7||t[6]===8||(t[s+(h>0?3:0)]-g)*h<=1e-4)continue;let e=Math.max(0,h*(t[s+(h>0?0:3)]-g)),n=t[l]-c[l],r=t[u]-c[u],i=t[l+3]-c[l],a=t[u+3]-c[u];if(e>1||n>d+1||i<-1||r>f+1||a<-1)continue;let o=Math.min(1,.1+.24*Math.sqrt((i-n)*(a-r)));_.push(n,r,i,a,e*e,1/(o*o))}for(let e=0;e<m;e++){let t=r[a+e],n=f*e/(m-1);for(let e=0;e<p;e++){let r=d*e/(p-1),a=1;for(let e=0;e<_.length;e+=6){let t=Math.max(0,_[e]-r,r-_[e+2]),i=Math.max(0,_[e+1]-n,n-_[e+3]),o=t*t+i*i+_[e+4],s=Math.max(0,1-o*_[e+5]);a=Math.min(a,1-.33*s**2-.41/(1+235*o))}t[i+e]=Math.round(255*a)}}let v=t.length/13;for(let e=0;e<4;e++){let n=e&1,r=e>>1,o=[c[0],c[1],c[2]];o[s]=g,o[l]=c[l]+d*n,o[u]=c[u]+f*r;let _=[0,0,0];_[s]=h,t.push(...o,..._,c[6],d*n,f*r,d,f,i+.5+(p-1)*n,a+.5+(m-1)*r)}let y=h===(s===1?-1:1)?[0,1,2,2,1,3]:[0,2,1,1,2,3];for(let e of y)n.push(v+e);i+=p}}}let c=new Uint8Array(ao*o);for(let[e,t]of r.entries())c.set(t,e*ao);return{vertices:new Float32Array(t),indices:new Uint16Array(n),shade:c,width:ao,height:o,windows:new Float32Array(s)}}var co=`${z}
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in float a_material;
layout(location = 3) in vec4 a_surface;
layout(location = 4) in vec2 a_light;
uniform mat4 u_vp;
out vec3 v_world;
flat out vec3 v_normal;
flat out int v_mat;
out vec4 v_surface;
out vec2 v_light;
void main() {
  v_world = a_pos;
  v_normal = a_normal;
  v_mat = int(a_material);
  v_surface = a_surface;
  v_light = a_light;
  gl_Position = u_vp * vec4(a_pos, 1.0);
}`,lo=`
uniform vec4 u_windows[2]; // YZ bounds of the two glazed bays on the west wall
float pane(vec2 p, vec4 bounds, float feather) {
  vec2 side = min(p - bounds.xy, bounds.zw - p);
  return smoothstep(-feather, feather, min(side.x, side.y));
}
float panes(vec2 p, float feather) {
  return max(pane(p, u_windows[0], feather), pane(p, u_windows[1], feather));
}`,uo=`${z}${lo}
in vec3 v_world;
flat in int v_mat;
void main() {
  if (v_mat == 8 || (v_mat == 1 && v_world.x < -5.99 && panes(v_world.yz, 0.001) > 0.5)) discard;
}`,es=`${z}${B}${lo}${un}
in vec3 v_world;
flat in vec3 v_normal;
flat in int v_mat;
in vec4 v_surface;
in vec2 v_light;
uniform sampler2D u_ambient;
uniform highp sampler2DShadow u_daylight;
uniform sampler2D u_detail;
uniform mat4 u_light;
uniform vec3 u_eye;
uniform vec3 u_drone;
out vec4 color;

// A tent over 5x5 texels in nine bilinear reads: with fewer, the edges of the window light wave.
float daylight(vec3 position) {
  vec3 p = (u_light * vec4(position, 1.0)).xyz * 0.5 + 0.5;
  p.z -= 0.000024;
  vec2 size = vec2(textureSize(u_daylight, 0));
  vec2 texel = p.xy * size + 0.5;
  vec2 s = fract(texel);
  mat3x2 weight = mat3x2(4.0 - 3.0 * s, vec2(7.0), 1.0 + 3.0 * s);
  mat3x2 at = mat3x2((3.0 - 2.0 * s) / weight[0] - 2.0, (3.0 + s) / 7.0, s / weight[2] + 2.0);
  float sum = 0.0;
  for (int i = 0; i < 9; i++) {
    int x = i % 3, y = i / 3;
    vec2 uv = (floor(texel) - 0.5 + vec2(at[x].x, at[y].y)) / size;
    sum += weight[x].x * weight[y].y * texture(u_daylight, vec3(uv, p.z));
  }
  return sum / 144.0;
}

float lines(float distance_, float width, float feather) {
  return 1.0 - smoothstep(width, width + feather, abs(distance_));
}

float rectangle(vec2 p, vec2 extent, float feather) {
  vec2 d = abs(p) - extent;
  return 1.0 - smoothstep(0.0, feather, max(d.x, d.y));
}

// A soft reflection in the sealed floor. Project the reflection ray back to
// the actual glazed bays and the two rows of overhead fixtures.
vec3 reflectedGlazing(vec3 p, vec3 ray, float polish) {
  vec3 result = vec3(0.0);
  if (ray.x < -0.02) {
    vec2 hit = p.yz + ray.yz * ((-5.95 - p.x) / ray.x);
    float mullion = abs(fract((hit.x + (hit.x < 4.0 ? 3.0 : -5.0)) / 1.45 + 0.5) - 0.5);
    float bay = panes(hit, 0.45) * (0.32 + 0.68 * smoothstep(0.0, 0.15, mullion));
    bay *= 0.65 + 0.35 * smoothstep(0.0, 0.16, abs(hit.y - 2.53));
    result += vec3(0.32, 0.43, 0.54) * bay;
  }
  if (ray.y > 0.02 && p.y > 4.1) {
    vec2 hit = p.xz + ray.xz * ((11.94 - p.y) / ray.y);
    result += vec3(0.27, 0.36, 0.46) * pane(hit, vec4(-5., 1.48, 1.5, 3.26), 0.36);
  }
  vec2 top = p.xy + ray.xy * (3.67 / max(ray.z, 0.02));
  float toLamp = min(abs(abs(top.y - 0.4) - 2.0), abs(abs(top.y - 7.6) - 2.0));
  result += vec3(0.31, 0.26, 0.18) * rectangle(vec2(abs(top.x) - 2.325, toLamp), vec2(0.6, 0.03), 0.3);
  return result * polish * (0.16 + 0.86 * pow(1.0 - max(0.0, ray.z), 3.0));
}

void main() {
  vec3 p = v_world;
  vec3 n = v_normal;
  vec3 eye = normalize(u_eye - p);
  vec2 uv = v_surface.xy;
  vec2 size = v_surface.zw;
  vec2 st = uv / size;
  vec2 edge = min(uv, size - uv);
  float aa = clamp(max(length(dFdx(uv)), length(dFdy(uv))), 0.00045, 0.05);
  vec2 plan = abs(n.z) > 0.5 ? p.xy : vec2(abs(n.x) > 0.5 ? p.y : p.x, p.z);
  float dirt = vnoise(plan * 1.7);
  float rough = vnoise(plan * 18.0 + dirt * 1.6);
  vec4 grit = texture(u_detail, plan * 0.31) - 0.5;
  float grain = (grit.x + 0.46 * grit.y) * 0.13;
  float bevel = 1.0 - smoothstep(0.0, 0.008 + aa, min(edge.x, edge.y));
  vec3 paint = vec3(0.92, 0.92, 0.87);
  vec3 teal = vec3(0.15, 0.36, 0.385);
  vec3 orange = vec3(0.945, 0.405, 0.098);
  vec3 base = paint;
  vec3 reflected = vec3(0.0);
  float finish = 0.025;

  if (v_mat == 0) {
    // The lines stop short of obstacles. Scuffs and wear are attached to
    // the floor, independent of the pilot's speed and camera orientation.
    vec2 joint = abs(fract((p.xy + vec2(1.12, 0.75)) / 2.4 + 0.5) - 0.5) * 2.4;
    float seam = lines(min(joint.x, joint.y), 0.003, aa);
    vec2 swath = p.xy + (dirt - 0.5) * 0.012;
    float arc = abs(length(swath - vec2(-0.9, 2.2)) - 2.9);
    float skid = lines(arc - 0.16, 0.03, aa) + lines(arc - 0.02, 0.017, aa);
    float mottled = vnoise(p.xy * vec2(0.6, 0.8) + rough * 0.14);
    base = vec3(0.56, 0.56, 0.53) * (0.88 + 0.16 * mottled + 0.08 * rough + 0.065 * dirt
        + grain - 0.32 * seam - 0.1 * skid * dirt);
    // Faded floor paint at the service aisle and around the workbench.
    vec2 e = abs(p.xy - vec2(0.0, 7.0));
    vec2 zone = e - vec2(1.84, 0.94);
    float safety = lines(max(zone.x, zone.y), 0.027, aa) * step(0.74, max(e.x * 0.55, e.y));
    float path = lines(abs(p.x) - 1.03, 0.026, aa) * step(-0.47, p.y) * step(p.y, 5.55);
    float worn = 0.45 + 0.55 * rough;
    base = mix(base, vec3(0.94, 0.66, 0.21), max(safety, path) * worn);
    float radius = length(p.xy);
    float h = max(lines(abs(p.x) - 0.19, 0.04, aa) * step(abs(p.y), 0.32),
                  lines(p.y, 0.04, aa) * step(abs(p.x), 0.19));
    base = mix(base, teal, 0.87 * (1.0 - smoothstep(0.71, 0.73, radius)));
    base = mix(base, paint, max(h, lines(radius - 0.7, 0.0325, aa)) * (0.45 + 0.55 * worn));
    reflected = reflectedGlazing(p, reflect(-eye, n), 0.48 + 0.34 * dirt + grain);
    finish = 0.1;
  } else if (v_mat == 1) {
    // Limewashed blockwork, painted skirting and a line at bench height.
    float row = floor(p.z * 4.0);
    vec2 block = fract(plan * vec2(1.75, 4.) + vec2(0.5 * mod(row, 2.0), 0.0));
    vec2 gap = min(block, 1.0 - block) / vec2(1.75, 4.0);
    float mortar = lines(min(gap.x, gap.y), 0.002, aa);
    base = mix(teal, vec3(0.874, 0.848, 0.76), smoothstep(0.87, 0.87 + aa, p.z));
    base = mix(base, orange, lines(p.z - 0.98, 0.017, aa));
    if (p.z < 0.112) base = vec3(0.14, 0.174, 0.18);
    base *= 0.938 + dirt * 0.057 + rough * 0.066 - 0.094 * mortar + grain * 0.53;
  } else if (v_mat == 2) {
    float seam = abs(fract(p.x * 1.61 + 0.5) - 0.5);
    base = vec3(0.73, 0.73, 0.69) * (0.98 - 0.25 * lines(seam, 0.008, aa) + 0.03 * rough);
  } else if (v_mat == 3) {
    // A sawn end exposes plies; the face has small, meandering growth rings.
    float crossGrain = size.x > size.y ? uv.y : uv.x;
    float rings = crossGrain * (n.z == 0.0 ? 126.0 : 41.0) + dirt * 1.6 + rough * 0.31;
    float line = sin(rings * 6.2832) * (1.0 - smoothstep(0.004, 0.027, aa));
    base = vec3(0.77, 0.548, 0.31) * (0.90 + dirt * 0.20 + grain * 0.60 + line * 0.067);
    finish = 0.065;
  } else if (v_mat == 4 || v_mat == 5) {
    base = v_mat == 4 ? vec3(0.20, 0.249, 0.261) : orange;
    // Black warning bands stay on the front and back faces of the jambs.
    if (v_mat == 5 && size.y > 2.6 && size.x < 0.2 && n.y != 0.0) {
      float stripe = smoothstep(0.43, 0.50, fract((p.z + p.x) * 4.4));
      if (p.z < 0.42 || p.z > 2.31) base = mix(base, vec3(0.157, 0.147, 0.133), stripe);
    }
    base *= 0.94 + 0.09 * dirt + 0.07 * rough + grain * 0.7;
    finish = 0.21;
  } else if (v_mat == 6) {
    // Kraft paper with a tape seam, a way-up mark and a shipping sticker.
    base = vec3(0.724, 0.531, 0.31) * (0.96 + 0.1 * dirt + grain);
    float tape = lines(st.x - 0.5, 0.06, aa) * (n.z != 0.0 ? 1.0 : step(0.82, st.y));
    base = mix(base, vec3(0.855, 0.685, 0.436), tape);
    if (n.z == 0.0) {
      vec2 label = st - vec2(0.285, 0.55);
      float paper = rectangle(label, vec2(0.176, 0.119), aa);
      float code = step(0.58, hash21(vec2(floor(st.x * 173.0), 17.))) * step(0.0, label.y);
      base = mix(base, vec3(0.94, 0.92, 0.83) * (1.0 - 0.76 * code), paper * 0.87);
      vec2 a = st - vec2(st.x > 0.77 ? 0.84 : 0.70, 0.28);
      float arrows = max(rectangle(a, vec2(0.012, 0.073), aa),
        step(abs(a.x), 0.052) * step(0.04, a.y) * step(a.y + 1.3 * abs(a.x), 0.107));
      base = mix(base, vec3(0.16, 0.116, 0.095), arrows);
    }
  } else if (v_mat == 7) {
    color = vec4(screen(vec3(2.35, 1.98, 1.29) * (1.0 - 0.36 * bevel)), 1.0);
    return;
  } else if (v_mat == 8) {
    // Soft tree line outside. Its angular position is stable when the pilot
    // moves from one pane to the adjacent one.
    vec3 outRay = -eye;
    float horizon = vnoise(outRay.xy * 5.0) * 0.115 - 0.065 + 0.064 * vnoise(outRay.xy * 37.0);
    float sky = smoothstep(horizon - 0.086, horizon + 0.012, outRay.z);
    vec3 glass = mix(vec3(0.41, 0.53, 0.41), vec3(0.72, 0.98, 1.28), sky);
    float haze = smoothstep(0.0, 0.48, abs(outRay.z));
    color = vec4(screen(glass * (0.84 + 0.27 * haze + 0.06 * dirt + 0.077 * rough)), 1.0);
    return;
  } else if (v_mat == 9) {
    base = teal;
    if (size.x > 5.5 && size.y > 1.6 && n.x < -0.5) {
      // A pegboard with metal hooks and screwdrivers above the long bench.
      vec2 holes = fract(uv * 16.0) - 0.5;
      float hole = lines(length(holes), 0.078, aa * 10.) * (1.0 - smoothstep(0.014, 0.074, aa));
      base *= 1.0 - 0.72 * hole;
      vec2 pt = vec2(fract(uv.x * 4.0) - 0.5, uv.y - 0.93);
      float id = floor(uv.x * 4.0);
      float style = hash21(vec2(id, 4.0));
      if (style > 0.33) {
        float tool = rectangle(pt, vec2(0.15, 0.11), aa);
        float steel = rectangle(pt + vec2(0.0, 0.18), vec2(0.037, 0.12 + style * 0.08), aa);
        base = mix(base, paint, steel);
        base = mix(base, style > 0.65 ? orange : vec3(0.093, 0.109, 0.118), tool);
      }
    } else if (size.y > 2.8 && n.y < -0.5) {
      base *= 0.9 + 0.10 * smoothstep(0.0, 0.2, abs(fract(p.x * 7.0) - 0.5));
    }
    finish = 0.095;
  } else if (v_mat == 10) {
    base = vec3(0.145, 0.162, 0.172) * (1.0 + grain + 0.09 * rough);
  }

  float occlusion = texture(u_ambient, v_light / vec2(textureSize(u_ambient, 0))).r;
  float tilt = 0.5 + 0.5 * n.z;
  float windowWash = (1.0 - smoothstep(-6.0, 2.0, p.x)) * (1.0 - 0.70 * max(n.x, 0.0));
  float direct = max(0., dot(n, u_sun)) * daylight(p);
  vec3 bounce = mix(vec3(0.39, 0.34, 0.285), vec3(0.60, 0.71, 0.81), tilt);
  bounce += vec3(0.36, 0.50, 0.65) * windowWash;
  float toLamp = min(abs(abs(p.y - 0.4) - 2.0), abs(abs(p.y - 7.6) - 2.0));
  float lamp = exp(-0.35 * (toLamp * toLamp + pow(abs(abs(p.x) - 2.325), 2.0)));
  bounce += vec3(0.30, 0.256, 0.18) * lamp * (0.52 + 0.48 * max(n.z, 0.0));
  vec3 reflection = reflect(-eye, n);
  vec3 spec = vec3(1.0, 0.78, 0.5) * pow(max(0.0, dot(reflection, u_sun)), 32.0) * direct;
  float rim = pow(1.0 - max(0.0, dot(n, eye)), 4.0);
  vec3 diffuse = bounce * occlusion + vec3(3.92, 2.82, 1.65) * direct;
  vec3 radiance = linear(base) * diffuse + reflected * occlusion;
  radiance += finish * (spec + vec3(0.26, 0.31, 0.37) * (bevel + rim)) * occlusion;
  // Project a soft, height-dependent contact on the actual surface below.
  float up = u_drone.z - p.z;
  bool watched = u_aircraft.w > 0.0;
  if (watched) radiance *= aircraftShadow(p, n, direct);
  if (n.z > 0.0 && up >= 0.0 && up < 2.8) {
    float r = length(p.xy - u_drone.xy);
    // On the ground the shadow of the aircraft already has its own contact.
    float depth = 0.61 * exp(-up * 1.5) * (watched ? 1.0 - exp(-up * 9.0) : 1.0);
    radiance *= 1.0 - depth * (1.0 - smoothstep(0.045, 0.11 + 0.26 * up, r));
  }
  color = vec4(screen(radiance), 1.0);
}`,ts={shade:[co,uo],room:[co,es]},ns=[960,540],rs=8,is=2048,as=260,os=52,ss=1536,H=1024,cs=[{heart:[.021,.027,.013],sheet:[0,2]},{heart:[.02,.032,.013],sheet:[2,1]},{heart:[.036,.04,.018],sheet:[3,1]}],ls={neo:{bend:0,chip:[.34,0,.13,.012]},whoop:{bend:.3,chip:[.5,.0025,.3,.035]},eye:{bend:0,chip:[0,0,0,.008]}},us=1/160,ds=90,ec=.53;function U(e,[t,n]){let r=ie(e,t,n);if(!e.getProgramParameter(r,e.LINK_STATUS))throw Error(e.getProgramInfoLog(r)??`link`);let i=new Map;return{use:()=>e.useProgram(r),at:t=>(i.has(t)||i.set(t,e.getUniformLocation(r,t)),i.get(t)??null)}}function W(e,t,n){let r=e.createTexture();e.activeTexture(e.TEXTURE0+t),e.bindTexture(e.TEXTURE_2D,r);let i=[[e.TEXTURE_MIN_FILTER,n],[e.TEXTURE_MAG_FILTER,n===e.NEAREST?e.NEAREST:e.LINEAR],[e.TEXTURE_WRAP_S,e.CLAMP_TO_EDGE],[e.TEXTURE_WRAP_T,e.CLAMP_TO_EDGE]];for(let[t,n]of i)e.texParameteri(e.TEXTURE_2D,t,n);return r}function G(e,t,n,r=e.STATIC_DRAW){let i=e.createBuffer();return e.bindBuffer(t,i),e.bufferData(t,n,r),i}function tc(e){let{data:t}=e.getContext(`2d`).getImageData(0,0,e.width,e.height),n=[0,0,0];for(let e=0;e<t.length;e+=116)for(let r of[0,1,2])n[r]+=(t[e+r]/255)**2.2;return n.map(e=>e*116/t.length)}function K(e,t,n,r,i,a=0){e.enableVertexAttribArray(t),e.vertexAttribPointer(t,n,e.FLOAT,!1,r,i),e.vertexAttribDivisor(t,a)}function nc(e,t,n){if(!n){e.uniform4f(t.at(`u_aircraft`),0,0,0,0);return}let{guard:r}=k(!!n.view.observer?.whoop);e.uniform4f(t.at(`u_aircraft`),...n.centre,r),e.uniformMatrix3fv(t.at(`u_body`),!1,n.basis)}function rc(e,t,n,r){let i=U(e,li),a=w(ro,...io),o=t=>{let{vertices:n,indices:r,opaque:i}=lt(t),a=e.createVertexArray();return e.bindVertexArray(a),G(e,e.ARRAY_BUFFER,n),G(e,e.ELEMENT_ARRAY_BUFFER,r),K(e,0,3,48,0),K(e,1,3,48,12),K(e,2,3,48,24),K(e,3,1,48,36),K(e,4,2,48,40),{vao:a,opaque:i,props:r.length-i}},s=new Map;return(c,l,u)=>{let{centre:d,basis:f,turns:p,view:m}=c,{observer:h,workshop:g}=m;if(!h)return;let{whoop:_,shafts:v}=h,y=s.get(_)??o(_);s.set(_,y),e.bindVertexArray(y.vao),i.use(),e.uniformMatrix4fv(i.at(`u_vp`),!1,l),e.uniformMatrix3fv(i.at(`u_body`),!1,f),e.uniformMatrix4fv(i.at(`u_light`),!1,g?a:n),e.uniformMatrix4fv(i.at(`u_focus`),!1,r),e.uniform3fv(i.at(`u_sun`),g?ro:t),e.uniform3fv(i.at(`u_eye`),h.eye),e.uniform3fv(i.at(`u_centre`),d),e.uniform4fv(i.at(`u_turns`),p),e.uniform4fv(i.at(`u_hz`),v),e.uniform2fv(i.at(`u_lens`),c.lens),e.uniform1i(i.at(`u_shadow`),g?10:4),e.uniform1i(i.at(`u_close`),6),e.uniform1i(i.at(`u_canopy`),5),e.uniform1i(i.at(`u_whoop`),+!!_),e.uniform1i(i.at(`u_indoor`),+!!g),e.uniform1f(i.at(`u_exposure`),g?1.15:u),e.enable(e.DEPTH_TEST),e.disable(e.CULL_FACE),e.drawElements(e.TRIANGLES,y.opaque,e.UNSIGNED_SHORT,0),e.depthMask(!1),e.enable(e.BLEND),e.blendFuncSeparate(e.SRC_ALPHA,e.ONE_MINUS_SRC_ALPHA,e.ZERO,e.ONE),e.drawElements(e.TRIANGLES,y.props,e.UNSIGNED_SHORT,y.opaque*2),e.disable(e.BLEND),e.depthMask(!0),e.bindVertexArray(null)}}function ic(e,t){if(!t.length)throw Error(`Empty workshop`);let n=so(t),r=e.createVertexArray();e.bindVertexArray(r),G(e,e.ARRAY_BUFFER,n.vertices),G(e,e.ELEMENT_ARRAY_BUFFER,n.indices),K(e,0,3,52,0),K(e,1,3,52,12),K(e,2,1,52,24),K(e,3,4,52,28),K(e,4,2,52,44),W(e,9,e.LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.R8,n.width,n.height,0,e.RED,e.UNSIGNED_BYTE,n.shade);let i=W(e,10,e.LINEAR),a=1536;e.texStorage2D(e.TEXTURE_2D,1,e.DEPTH_COMPONENT24,a,a),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_COMPARE_MODE,e.COMPARE_REF_TO_TEXTURE),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_COMPARE_FUNC,e.LEQUAL);let o=U(e,ts.shade),s=U(e,ts.room),c=w(ro,...io),l=e.createFramebuffer();e.bindFramebuffer(e.FRAMEBUFFER,l),e.framebufferTexture2D(e.FRAMEBUFFER,e.DEPTH_ATTACHMENT,e.TEXTURE_2D,i,0),e.drawBuffers([e.NONE]),e.readBuffer(e.NONE),e.viewport(0,0,a,a),e.enable(e.DEPTH_TEST),e.disable(e.CULL_FACE),e.clear(e.DEPTH_BUFFER_BIT),o.use(),e.uniformMatrix4fv(o.at(`u_vp`),!1,c),e.uniform4fv(o.at(`u_windows[0]`),n.windows),e.enable(e.POLYGON_OFFSET_FILL),e.polygonOffset(2.4,2),e.drawElements(e.TRIANGLES,n.indices.length,e.UNSIGNED_SHORT,0),e.disable(e.POLYGON_OFFSET_FILL),e.deleteFramebuffer(l),e.bindVertexArray(null);let u=n.indices.length;return s.use(),e.uniformMatrix4fv(s.at(`u_light`),!1,c),e.uniform4fv(s.at(`u_windows[0]`),n.windows),e.uniform3fv(s.at(`u_sun`),ro),e.uniform1i(s.at(`u_ambient`),9),e.uniform1i(s.at(`u_daylight`),10),e.uniform1i(s.at(`u_detail`),7),e.uniform1f(s.at(`u_exposure`),1.15),(t,n,i)=>{e.enable(e.CULL_FACE),e.enable(e.DEPTH_TEST),e.clear(e.COLOR_BUFFER_BIT),e.bindVertexArray(r),s.use(),nc(e,s,i),e.uniformMatrix4fv(s.at(`u_vp`),!1,n),e.uniform3fv(s.at(`u_eye`),t.at),e.uniform3fv(s.at(`u_drone`),t.drone),e.drawElements(e.TRIANGLES,u,e.UNSIGNED_SHORT,0),e.disable(e.CULL_FACE),e.bindVertexArray(null)}}function ac({trees:e,photos:t,grid:n}){let r=[];e.forEach(({stand:e},t)=>{for(let n=0;n<e.length;n+=8){let i=Array.from(e.subarray(n,n+8));i[5]=t,r.push(...i)}});let[i,a]=t;if(i&&a){let{width:e,height:t}=a.image,o=new OffscreenCanvas(e,t).getContext(`2d`,{willReadFrequently:!0});if(!o)throw Error(`canvas`);o.drawImage(a.image,0,0);let[s=0,c=0,l=1,u=1]=i.xform,d={west:-s/l,east:(1-s)/l,south:(c-1)/u,north:c/u},f=ia(o.getImageData(0,0,e,t).data,e,t,a.xform,d);for(let e=0;e<f.length;e+=4){let[t=0,i=0,a=0,o=0]=f.subarray(e,e+4),s=a<2?2:+(a>2.4&&o<.05),c=[1.7*a,3.1*a,1.05*a][s];r.push(t,i,E(n,t,i),c*(.88+.24*(o*97%1)),a,4+s,0,o)}}return new Float32Array(r)}function oc(e,t,n){let r=U(e,V.portrait),i=U(e,V.far),[a,o]=[256,4],s=e.createFramebuffer();e.bindFramebuffer(e.FRAMEBUFFER,s);for(let t of[0,1]){let r=W(e,15+t,e.LINEAR_MIPMAP_LINEAR);e.texStorage2D(e.TEXTURE_2D,6,e.RGBA8,a*o,a*n.length),e.framebufferTexture2D(e.FRAMEBUFFER,e.COLOR_ATTACHMENT0+t,e.TEXTURE_2D,r,0)}let c=e.createRenderbuffer();if(e.bindRenderbuffer(e.RENDERBUFFER,c),e.renderbufferStorage(e.RENDERBUFFER,e.DEPTH_COMPONENT24,a*o,a*n.length),e.framebufferRenderbuffer(e.FRAMEBUFFER,e.DEPTH_ATTACHMENT,e.RENDERBUFFER,c),e.drawBuffers([e.COLOR_ATTACHMENT0,e.COLOR_ATTACHMENT1]),e.checkFramebufferStatus(e.FRAMEBUFFER)!==e.FRAMEBUFFER_COMPLETE)throw Error(`framebuffer`);e.viewport(0,0,a*o,a*n.length),e.enable(e.DEPTH_TEST),e.clear(e.COLOR_BUFFER_BIT|e.DEPTH_BUFFER_BIT),r.use(),e.uniform1i(r.at(`u_detail`),7),e.uniform1i(r.at(`u_leaves`),11),n.forEach(({crown:t,meshes:[n]},i)=>{let o=cs[i];if(!n||!o)return;let[s,c]=[[6,3.4],[11,3.6],[1.9,1.7]][i];e.uniform2fv(r.at(`u_crown`),t),e.uniform3fv(r.at(`u_heart`),o.heart),e.uniform2iv(r.at(`u_sheet`),o.sheet);let[l,u]=[1/(R[0]*c),1/(R[1]*s)];e.uniformMatrix4fv(r.at(`u_vp`),!1,[l,0,0,0,0,0,.5/c,0,0,u,0,0,0,-.5*s*u,0,1]),e.bindVertexArray(n.vao),e.bindBuffer(e.ARRAY_BUFFER,n.places);for(let[t,r]of[2,8,14,21].entries()){let o=(.5+r)/25.71,l=[0,0,0,s,c,c*.067,t*1.7,o];e.bufferSubData(e.ARRAY_BUFFER,0,new Float32Array(l)),e.viewport(t*a,i*a,a,a),e.drawElementsInstanced(e.TRIANGLES,n.count,e.UNSIGNED_INT,0,1)}}),e.deleteFramebuffer(s),e.deleteRenderbuffer(c);for(let t of[0,1])e.activeTexture(e.TEXTURE0+15+t),e.generateMipmap(e.TEXTURE_2D);let l=e.createVertexArray();return e.bindVertexArray(l),G(e,e.ARRAY_BUFFER,t),K(e,0,4,32,0,1),K(e,1,4,32,16,1),e.bindVertexArray(null),{far:i,draw(){e.uniform1i(i.at(`u_tint`),15),e.uniform1i(i.at(`u_face`),16),e.uniform2fv(i.at(`u_swap`),ee),e.bindVertexArray(l),e.drawArraysInstanced(e.TRIANGLE_STRIP,0,4,t.length/8)}}}function sc(e,t){let n=ac(t),r=U(e,V.sky),i=U(e,V.terrain),a=U(e,V.tree),o=U(e,V.shadow),s=U(e,V.grass),c=U(e,V.walker),l=e.createVertexArray(),{grid:u,sun:d}=t,f=w(d,as),p=w(d,os),h=on(t.trees,as,H);W(e,0,e.NEAREST),e.pixelStorei(e.UNPACK_ALIGNMENT,1),e.texImage2D(e.TEXTURE_2D,0,e.R32F,u.nx,u.ny,0,e.RED,e.FLOAT,u.heights);let _=e.getExtension(`EXT_texture_filter_anisotropic`);t.photos.forEach((t,n)=>{W(e,1+n,e.LINEAR_MIPMAP_LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,e.RGBA,e.UNSIGNED_BYTE,t.image),t.image.close(),e.generateMipmap(e.TEXTURE_2D),_&&e.texParameterf(e.TEXTURE_2D,_.TEXTURE_MAX_ANISOTROPY_EXT,8)});let y=(t,n)=>{let r=W(e,t,e.LINEAR);return e.texStorage2D(e.TEXTURE_2D,1,e.DEPTH_COMPONENT24,n,n),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_COMPARE_MODE,e.COMPARE_REF_TO_TEXTURE),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_COMPARE_FUNC,e.LEQUAL),r},b=y(4,is);W(e,5,e.LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.RG8,H,H,0,e.RG,e.UNSIGNED_BYTE,h);let C=y(6,ss);W(e,7,e.LINEAR_MIPMAP_LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,512,512,0,e.RGBA,e.UNSIGNED_BYTE,ut()),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_S,e.REPEAT),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_T,e.REPEAT),e.generateMipmap(e.TEXTURE_2D);let T=()=>{e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_S,e.REPEAT),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_T,e.REPEAT),e.generateMipmap(e.TEXTURE_2D),_&&e.texParameterf(e.TEXTURE_2D,_.TEXTURE_MAX_ANISOTROPY_EXT,8)},te=dt();W(e,12,e.LINEAR_MIPMAP_LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.SRGB8_ALPHA8,e.RGBA,e.UNSIGNED_BYTE,te),T();let ne=tc(te);W(e,13,e.LINEAR_MIPMAP_LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,512,512,0,e.RGBA,e.UNSIGNED_BYTE,en()),T(),W(e,14,e.LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,e.RGBA,e.UNSIGNED_BYTE,t.sky),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_S,e.REPEAT),t.sky.close(),W(e,8,e.LINEAR_MIPMAP_LINEAR),e.pixelStorei(e.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!0),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,e.RGBA,e.UNSIGNED_BYTE,tn()),e.generateMipmap(e.TEXTURE_2D),W(e,11,e.LINEAR_MIPMAP_LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,e.RGBA,e.UNSIGNED_BYTE,an()),e.pixelStorei(e.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!1),e.generateMipmap(e.TEXTURE_2D),_&&e.texParameterf(e.TEXTURE_2D,_.TEXTURE_MAX_ANISOTROPY_EXT,4);let re=t.rings.map((t,n)=>{let r=e.createVertexArray();e.bindVertexArray(r);let i=!n&&t.step===3&&u.cell===5;return G(e,e.ARRAY_BUFFER,i?t.verts.map(x):t.verts),K(e,0,2,8,0),G(e,e.ELEMENT_ARRAY_BUFFER,t.indices),{vao:r,count:t.indices.length,step:i?u.cell:t.step}}),ie=t.trees.map(({crown:t,stand:n},r)=>({crown:t,stand:n,lists:[new Float32Array(n.length),new Float32Array(n.length)],meshes:[!0,!1].map(t=>{let{verts:i,indices:a}=sa(r,t),o=e.createVertexArray();e.bindVertexArray(o),G(e,e.ARRAY_BUFFER,i),K(e,0,3,32,0),K(e,1,3,32,12),K(e,2,2,32,24),G(e,e.ELEMENT_ARRAY_BUFFER,a);let s=G(e,e.ARRAY_BUFFER,n.byteLength,e.DYNAMIC_DRAW);return K(e,3,4,32,0,1),K(e,4,4,32,16,1),{vao:o,count:a.length,places:s}})})),ae=oc(e,n,ie),D={vao:e.createVertexArray(),count:0,verts:null,index:null};e.bindVertexArray(D.vao),D.verts=G(e,e.ARRAY_BUFFER,to*24,e.DYNAMIC_DRAW),K(e,0,3,24,0),K(e,1,3,24,12),D.index=G(e,e.ELEMENT_ARRAY_BUFFER,to*12,e.DYNAMIC_DRAW),e.bindVertexArray(null);let O=e.createFramebuffer();e.bindFramebuffer(e.FRAMEBUFFER,O),e.drawBuffers([e.NONE]),e.readBuffer(e.NONE),e.enable(e.DEPTH_TEST),o.use();for(let[t,n,r]of[[b,f,is],[C,p,ss]]){e.framebufferTexture2D(e.FRAMEBUFFER,e.DEPTH_ATTACHMENT,e.TEXTURE_2D,t,0),e.viewport(0,0,r,r),e.clear(e.DEPTH_BUFFER_BIT),e.uniformMatrix4fv(o.at(`u_vp`),!1,n);for(let n of ie){let r=n.meshes[0];if(!r)continue;e.uniform2fv(o.at(`u_crown`),n.crown),e.bindVertexArray(r.vao),e.bindBuffer(e.ARRAY_BUFFER,r.places);let[i,a]=n.lists;if(!i||!a)continue;let s=t===C?g(n.stand,[0,0,0],i,a)[0]:n.stand.length/8;s&&(e.bufferSubData(e.ARRAY_BUFFER,0,t===C?i:n.stand,0,s*8),e.drawElementsInstanced(e.TRIANGLES,r.count,e.UNSIGNED_INT,0,s))}}e.deleteFramebuffer(O);let k=U(e,V.lens),oe=Math.min(4,e.getParameter(e.MAX_SAMPLES)),[A,se,j]=[e.createFramebuffer(),e.createFramebuffer(),e.createFramebuffer()],le=e.createRenderbuffer(),ue=e.createRenderbuffer(),de=e.createRenderbuffer(),et=W(e,17,e.LINEAR);function tt(t,n){e.bindFramebuffer(e.FRAMEBUFFER,t);for(let[t,r,i,a,o,s]of n)e.bindRenderbuffer(e.RENDERBUFFER,r),e.renderbufferStorageMultisample(e.RENDERBUFFER,s,i,a,o),e.framebufferRenderbuffer(e.FRAMEBUFFER,t,e.RENDERBUFFER,r);if(e.checkFramebufferStatus(e.FRAMEBUFFER)!==e.FRAMEBUFFER_COMPLETE)throw Error(`framebuffer`)}tt(j,[[e.COLOR_ATTACHMENT0,de,e.RGBA8,ns[0],ns[1],0]]);let nt=[0,0];function rt(t,n){(nt[0]!==t||nt[1]!==n)&&(nt=[t,n],tt(A,[[e.COLOR_ATTACHMENT0,le,e.RGBA8,t,n,oe],[e.DEPTH_ATTACHMENT,ue,e.DEPTH_COMPONENT24,t,n,oe]]),e.activeTexture(e.TEXTURE0+17),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,t,n,0,e.RGBA,e.UNSIGNED_BYTE,null),e.bindFramebuffer(e.FRAMEBUFFER,se),e.framebufferTexture2D(e.FRAMEBUFFER,e.COLOR_ATTACHMENT0,e.TEXTURE_2D,et,0))}function it(t,n,r){e.bindFramebuffer(e.FRAMEBUFFER,t),e.viewport(0,0,n,r),e.disable(e.DEPTH_TEST),e.disable(e.CULL_FACE),k.use(),e.uniform4f(k.at(`u_lens`),M[0],M[1],M[2],t?-1:1),e.bindVertexArray(l),e.drawArrays(e.TRIANGLES,0,3)}let M=[1,1,0],N;function P(t,n,r,{bend:i,chip:a}){M=[n,r,i];let{f:o,r:s,u:c}=t,l=N??t,u=(t.time??0)-(l.time??0),f=u>0&&u<.1&&l.epoch===t.epoch&&!l.observer&&!t.observer;k.use(),e.uniform1i(k.at(`u_picture`),17),e.uniform1f(k.at(`u_time`),t.time??0),e.uniform4fv(k.at(`u_chip`),a),e.uniform1f(k.at(`u_shutter`),f?Math.min(1,us/u):0),e.uniformMatrix3fv(k.at(`u_was`),!1,[s,c,o].flatMap(e=>[m(l.r,e),m(l.u,e),m(l.f,e)])),e.uniform3f(k.at(`u_sun`),m(d,s),m(d,c),t.workshop?0:m(d,o)),N=t}let F=[[0,0,S[0],S[1]],[S[0],S[1],ee[0],ee[1]]],at=1,I;function ot(e){let[t,n,r]=e.at,i=Math.floor(((t+e.f[0]*1.5)/(2*as)+.5)*H),a=Math.floor(((n+e.f[1]*1.5)/(2*as)+.5)*H),o=i>=0&&i<H&&a>=0&&a<H?(h[(i+a*H)*2]??0)/255:0,s=r-E(u,t,n),c=1.02+.41*(o*Math.max(0,Math.min(1,(8-s)/4)))-.24*Math.max(0,e.f[2]),l=(e.time??0)-(I?.time??0);return!I||e.epoch!==I.epoch||e.workshop!==I.workshop||!!e.observer!=!!I.observer||l<0?at=c:at+=(c-at)*(1-Math.exp(-l/(c<at?.22:.54))),I=e,s}let st,ct,lt=ce(u,t.workshop);function L(n,o,m,h,_){let v=ot(n),y=n.time??0,b=t=>{t.use(),e.uniform1f(t.at(`u_exposure`),at),e.uniform1f(t.at(`u_time`),y+(n.preflight??0)),e.uniform1f(t.at(`u_windTime`),y),e.uniform1i(t.at(`u_wind`),+!!n.wind),e.uniform3fv(t.at(`u_sun`),d),e.uniform3fv(t.at(`u_eye`),n.at),e.uniformMatrix4fv(t.at(`u_vp`),!1,o),e.uniformMatrix4fv(t.at(`u_light`),!1,f),e.uniformMatrix4fv(t.at(`u_focus`),!1,p),e.uniform1i(t.at(`u_shadow`),4),e.uniform1i(t.at(`u_canopy`),5),e.uniform1i(t.at(`u_close`),6),e.uniform1i(t.at(`u_detail`),7),e.uniform1i(t.at(`u_sprays`),8),e.uniform1i(t.at(`u_leaves`),11),e.uniform3fv(t.at(`u_drone`),n.drone)};e.disable(e.DEPTH_TEST),e.disable(e.CULL_FACE),b(r),e.uniform1i(r.at(`u_dome`),14),e.uniform3fv(r.at(`u_f`),n.f),e.uniform3f(r.at(`u_r`),n.r[0]*n.tan,n.r[1]*n.tan,n.r[2]*n.tan);let x=n.tan/m;e.uniform3f(r.at(`u_u`),n.u[0]*x,n.u[1]*x,n.u[2]*x),e.bindVertexArray(l),e.drawArrays(e.TRIANGLES,0,3),e.enable(e.DEPTH_TEST);let S=n=>{b(n),e.uniform4f(n.at(`u_grid`),u.west,u.south,u.cell,0),e.uniform1i(n.at(`u_heights`),0),e.uniform3fv(n.at(`u_mean`),t.mean),t.photos.forEach((t,r)=>{e.uniform1i(n.at(`u_ortho${r}`),1+r),e.uniform4fv(n.at(`u_xform[${r}]`),t.xform),e.uniform2fv(n.at(`u_edge[${r}]`),t.edge)})};if(S(i),e.uniform1i(i.at(`u_meadow`),12),e.uniform1i(i.at(`u_relief`),13),e.uniform3fv(i.at(`u_straw`),ne),nc(e,i,_),e.uniform3f(i.at(`u_walker`),h?.[0]??0,h?.[1]??0,+!!h),e.enable(e.CULL_FACE),re.forEach((t,r)=>{r&&e.enable(e.POLYGON_OFFSET_FILL),e.polygonOffset(r,1.5*r),e.uniform2f(i.at(`u_origin`),Math.round(n.at[0]/t.step)*t.step,Math.round(n.at[1]/t.step)*t.step),e.bindVertexArray(t.vao),e.drawElements(e.TRIANGLES,t.count,e.UNSIGNED_INT,0)}),e.disable(e.POLYGON_OFFSET_FILL),e.disable(e.CULL_FACE),e.enable(e.SAMPLE_ALPHA_TO_COVERAGE),e.colorMask(!0,!0,!0,!1),b(a),ie.forEach((t,r)=>{let[i,o]=t.lists,s=cs[r];if(!i||!o||!s)return;let c=g(t.stand,n.at,i,o,n,m);e.uniform2fv(a.at(`u_crown`),t.crown),e.uniform3fv(a.at(`u_heart`),s.heart),e.uniform2iv(a.at(`u_sheet`),s.sheet),t.meshes.forEach((n,r)=>{let i=c[r],o=t.lists[r],s=F[r];i&&o&&s&&(e.uniform4fv(a.at(`u_fade`),s),e.bindVertexArray(n.vao),e.bindBuffer(e.ARRAY_BUFFER,n.places),e.bufferSubData(e.ARRAY_BUFFER,0,o,0,i*8),e.drawElementsInstanced(e.TRIANGLES,n.count,e.UNSIGNED_INT,0,i))})}),b(ae.far),ae.draw(),e.colorMask(!0,!0,!0,!0),e.disable(e.SAMPLE_ALPHA_TO_COVERAGE),h){let t=no(h,u,d);b(c),e.bindVertexArray(D.vao),e.bindBuffer(e.ARRAY_BUFFER,D.verts),e.bufferSubData(e.ARRAY_BUFFER,0,t.vertices),e.bufferSubData(e.ELEMENT_ARRAY_BUFFER,0,t.indices),e.drawElements(e.TRIANGLES,t.indices.length,e.UNSIGNED_SHORT,0)}if(v<25){e.enable(e.SAMPLE_ALPHA_TO_COVERAGE),e.colorMask(!0,!0,!0,!1),S(s),e.bindVertexArray(l);for(let t of[ec,ec*.44]){let r=ds*t*.5;if(v>r+1)continue;let i=e=>Math.round((n.at[e]+n.f[e]*r*.4)/t)*t;e.uniform2f(s.at(`u_origin`),i(0),i(1)),e.uniform1f(s.at(`u_step`),t),e.uniform1i(s.at(`u_side`),ds),e.drawArraysInstanced(e.TRIANGLES,0,12,8100)}e.colorMask(!0,!0,!0,!0),e.disable(e.SAMPLE_ALPHA_TO_COVERAGE)}e.bindVertexArray(null)}let nn=new Uint8Array(rs+ns[0]*ns[1]*4);nn[0]=2;let rn=e.createBuffer(),R=null,z=e.getExtension(`WEBGL_debug_renderer_info`);return{draw:function(n,r,i,a){rt(r,i);let o=r/i,s=lt(n,o),c=ls[s?`eye`:n.whoop?`whoop`:`neo`],l=(1+c.bend*(1+1/(o*o)))/(1+c.bend),u=s?.view??n,m={...u,tan:u.tan*l},h=v(m,o,m.workshop);m.workshop&&(st??=ic(e,t.workshop)),e.bindFramebuffer(e.FRAMEBUFFER,A),e.viewport(0,0,r,i),e.depthMask(!0),e.clear(e.DEPTH_BUFFER_BIT),m.workshop&&st?(st(m,h,s),I=void 0):L(m,h,o,a,s),s&&(ct??=rc(e,d,f,p),ct(s,h,at)),e.bindFramebuffer(e.READ_FRAMEBUFFER,A),e.bindFramebuffer(e.DRAW_FRAMEBUFFER,se),e.blitFramebuffer(0,0,r,i,0,0,r,i,e.COLOR_BUFFER_BIT,e.NEAREST),P(m,m.tan,o,c),it(null,r,i)},capture:function(t){if(R)return!1;let[n,r]=ns;it(j,n,r),e.bindFramebuffer(e.READ_FRAMEBUFFER,j),e.bindBuffer(e.PIXEL_PACK_BUFFER,rn),e.bufferData(e.PIXEL_PACK_BUFFER,n*r*4,e.STREAM_READ),e.readPixels(0,0,n,r,e.RGBA,e.UNSIGNED_BYTE,0),e.bindBuffer(e.PIXEL_PACK_BUFFER,null);let i=e.fenceSync(e.SYNC_GPU_COMMANDS_COMPLETE,0);return i&&(R={sync:i,at:t}),e.flush(),!0},collect:function(t){if(!R)return null;let n=e.clientWaitSync(R.sync,0,0);if(n===e.TIMEOUT_EXPIRED)return null;let{sync:r,at:i}=R;return R=null,e.deleteSync(r),n===e.WAIT_FAILED?null:(e.bindBuffer(e.PIXEL_PACK_BUFFER,rn),e.getBufferSubData(e.PIXEL_PACK_BUFFER,0,nn,rs),e.bindBuffer(e.PIXEL_PACK_BUFFER,null),new DataView(nn.buffer).setUint32(4,Math.max(0,Math.round(t-i)),!0),nn)},discard:function(){R&&e.deleteSync(R.sync),R=null},card:String(e.getParameter(z?z.UNMASKED_RENDERER_WEBGL:e.RENDERER))}}var cc=new URL(new URL(`sky.webp`,import.meta.url).href,``+import.meta.url).href;function lc(e){let t=new DataView(e).getUint32(0,!0),n=JSON.parse(new TextDecoder().decode(new Uint8Array(e,4,t))),r=4+t,i=({at:t,len:n})=>new Float32Array(e,r+t,n),a=({at:t,len:n})=>new Uint32Array(e,r+t,n);return{grid:{...n.grid,heights:i(n.grid.heights)},rings:n.rings.map(e=>({step:e.step,verts:i(e.verts),indices:a(e.indices)})),trees:n.trees.map(e=>({crown:e.crown,stand:i(e.stand)})),ortho:n.ortho,mean:n.mean,sun:n.sun,workshop:n.workshop??[]}}async function uc(e){let t=async e=>{let t=await fetch(e);if(!t.ok)throw Error(`${e}: ${t.status}`);return t},n=t=>new URL(`scene/${e}/${t}`,document.baseURI),r=async e=>createImageBitmap(await(await t(e)).blob()),{ortho:i,...a}=lc(await(await t(n(`scene.bin`))).arrayBuffer()),[o,...s]=await Promise.all([r(cc),...i.map(async({xform:e,fade:t},i)=>({image:await r(n(`ortho${i}.jpg`)),xform:e,edge:t}))]);return{...a,photos:s,sky:o}}var dc=250,el=1e4,tl=1e3/30,nl=3e4,rl=`released`,q=document.createElement(`canvas`);q.className=`invisible block h-full w-full`,q.setAttribute(`aria-hidden`,`true`);var J=null,il=null,Y=``,al=!1,X=[],Z=0,ol=0,Q=null,sl=null,cl=null,ll=0,ul=0,$=0,dl=4,eu=!1,tu=0,nu=0,ru=[],iu=0,au=C(),ou=1,su=_();r(`pose`).subscribe(e=>su.hear(e,performance.now()));var cu=new TextEncoder;function lu(e){let t=cu.encode(JSON.stringify(e)),n=new Uint8Array(t.length+1);n[0]=1,n.set(t,1),i(n)}function uu(){J?.discard(),sl=null,ul=$=nu=tu=ll=iu=0,eu=!1,ru=[]}function du(e){e||(T.value=null),q.classList.toggle(`invisible`,!e);for(let{copy:t}of X)t.classList.toggle(`invisible`,!e)}function ed(){for(let{box:e,copy:t}of X){if(!t.isConnected)continue;let[n,r]=h(e.clientWidth,e.clientHeight,devicePixelRatio,1);(t.width!==n||t.height!==r)&&(t.width=n,t.height=r),t.getContext(`2d`,{alpha:!1})?.drawImage(q,0,0,n,r)}}function td(e,t=!0){Y=String(e instanceof Error?e.message:e).slice(0,200),uu(),J=null,du(!1),lu({state:`off`,why:Y}),console.warn(`world`,Y),t&&setTimeout(()=>{Y=``},el)}async function nd(e){al=!0,lu({state:`loading`});try{if(!(il??=q.getContext(`webgl2`,{alpha:!1,antialias:!1,depth:!1,powerPreference:`high-performance`})))throw Error(`WebGL 2`);let t=await uc(e.version);if(!X.length||document.hidden||il.isContextLost()){for(let e of[t.sky,...t.photos.map(e=>e.image)])e.close();if(il.isContextLost())throw Error(`context lost`);return}J=sc(il,t),uu()}catch(e){td(e)}finally{al=!1}}q.addEventListener(`webglcontextlost`,e=>{e.preventDefault(),Y!==rl&&td(`context lost`,!1)}),q.addEventListener(`webglcontextrestored`,()=>{Y=``});function rd(){X.length&&(document.hidden?(Z&&cancelAnimationFrame(Z),Z=0,uu(),lu({state:`off`,why:`hidden`})):Z||=(lu({state:`loading`}),requestAnimationFrame(id)))}document.addEventListener(`visibilitychange`,rd);function id(e){if(document.hidden||!X.length)return;Z=requestAnimationFrame(id);let t=r(`scene`).peek();if(!t){Q&&uu(),cl=Q=null,du(!1);return}if(!J){!al&&!Y&&nd(t),e-$>=dc&&($=e,lu(Y?{state:`off`,why:Y}:{state:`loading`}));return}let n=su.at(e);if(!n)return;let a=t.readback&&n.observer?{...n,observer:null}:n;if(Q&&(Q.epoch!==a.epoch||Q.workshop!==a.workshop||!!Q.observer!=!!a.observer)&&(uu(),cl=null),Q=a,t.readback){let e=J.collect(performance.now());e&&i(e)}else ul&&=(J.discard(),0);let o=e-tu;tu=e,o>0&&o<100&&(!eu||o<dl*.75)&&(dl+=(o-dl)/20),eu=!1;let s=a.gesture!=null&&a.gesture!==cl;if(!s&&nu&&e-nu<(Math.round(t.rest/dl)-.5)*dl)return;nu=e;let c=X.at(-1)?.box;if(!c?.clientWidth||!c.clientHeight)return;let l=t.readback?Math.max(1,ns[0]/c.clientWidth/devicePixelRatio):1,[u,d]=h(c.clientWidth*l,c.clientHeight*l,devicePixelRatio,t.quality*ou);(q.width!==u||q.height!==d)&&(q.width=u,q.height=d,sl=null),q.style.imageRendering=t.fast?`pixelated`:`auto`;let f=!te(sl,a);try{(f||s)&&(J.draw(a,u,d,a.walker),eu=!0,s&&(cl=a.gesture??null,lu({state:`painted`,epoch:a.epoch,seq:a.seq,gesture:cl})),ed(),sl=a,T.value=a.observer?null:a,du(!0)),t.readback&&e>=ul-3&&J.capture(e)&&(ul=(e-ul<tl?ul:e)+tl)}catch(e){td(e);return}if(f?(ll&&e>ll&&(ru.push(Math.round((e-ll)*100)/100),ou=au(o)),ll=e,iu++):e-ll>=dc&&(ll=0),!$||e-$>=dc){let t=$?iu*1e3/(e-$):0;$=e,q.dataset.fps=t.toFixed(0),q.dataset.size=`${u}x${d}`,lu({state:`on`,w:u,h:d,fps:t,gpu:J.card,ms:ru,epoch:a.epoch,seq:a.seq,drawn:iu}),ru=[],iu=0}}function ad(){for(let{box:e,copy:t}of X.slice(0,-1))e.append(t);let e=X.at(-1);e?(e.copy.remove(),e.box.append(q)):q.remove(),sl=null,nu=0}function od(){let e=il?.getExtension(`WEBGL_lose_context`);e&&(Y=rl,J=null,du(!1),e.loseContext(),setTimeout(()=>e.restoreContext(),1e3))}function sd(e){let t=document.createElement(`canvas`);t.className=q.className,t.setAttribute(`aria-hidden`,`true`);let n={box:e,copy:t};return X.push(n),clearTimeout(ol),ad(),Z||rd(),()=>{X.splice(X.indexOf(n),1),t.remove(),ad(),X.length||(Z&&cancelAnimationFrame(Z),Z=0,uu(),cl=Q=null,ol=setTimeout(od,nl))}}function cd({onShow:n}){let r=e(`scene`);e(`pose`);let i=f(null),a=!!r;return p(()=>{if(a&&i.current)return n(),sd(i.current)},[a]),t(`div`,{ref:i,class:`pointer-events-none absolute inset-0`})}function ld({channel:e,fill:n,children:r,class:i}){let a=f(null),[o,s]=l(16/9);return p(()=>{if(a.current)return O(a.current,e,(e,t)=>s(e/t))},[e]),t(`div`,{class:c(`@container-size absolute inset-0 overflow-hidden`,i),children:t(`div`,{class:`absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2`,style:{aspectRatio:o,width:`${n?`max`:`min`}(100cqw, calc(100cqh * ${o}))`},children:[t(`canvas`,{ref:a,class:`block h-full w-full`}),e===0&&t(cd,{onShow:()=>s(16/9)}),r]})})}function ud({boxes:e}){return t(s,{children:e.map(e=>t(`div`,{class:c(`absolute border-2 border-current shadow-[0_0_0_1px_rgb(0_0_0/.5)]`,o[e.tone]),style:{left:`${e.x*100}%`,top:`${e.y*100}%`,width:`${e.w*100}%`,height:`${e.h*100}%`},children:t(`span`,{class:c(`absolute left-[-2px] whitespace-nowrap px-1.5 font-semibold text-ink text-xs`,u[e.tone],e.y>.05?`bottom-full`:`top-0`),children:e.label})},`${e.label}${e.x}${e.y}`))})}function dd({x:e,y:n,label:r,tone:i,ring:a}){return t(`div`,{class:c(`absolute inset-0`,o[i]),children:[a&&t(`svg`,{class:`absolute inset-0 h-full w-full`,viewBox:`0 0 1 1`,preserveAspectRatio:`none`,"aria-hidden":`true`,children:t(`polygon`,{points:a.map(e=>e.join()).join(` `),fill:`none`,stroke:`currentColor`,"stroke-width":`2`,"stroke-dasharray":`6 5`,"vector-effect":`non-scaling-stroke`})}),e>=0&&e<=1&&n>=0&&n<=1&&t(`span`,{class:`absolute grid -translate-x-1/2 -translate-y-full justify-items-center gap-1 pb-1`,style:{left:`${e*100}%`,top:`${n*100}%`},children:[t(`span`,{class:`on-video whitespace-nowrap font-medium text-sm`,children:r}),t(`span`,{class:`size-2 rotate-45 bg-current`})]})]})}function ef({children:e}){let n=r(`picture`).value,i=r(`boxes`).value,a=r(`aim`).value;return t(ld,{channel:0,fill:n.fill,class:c(!n.live&&`[&_canvas]:opacity-35`),children:[e,a&&t(dd,{...a}),t(ud,{boxes:i})]})}export{ef as n,ld as r,ud as t};