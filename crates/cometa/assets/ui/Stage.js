import{$ as e,D as t,Q as n,X as r,c as i,ct as a,dt as o,ft as s,j as c,n as l,ut as u}from"./layout.js";import{a as d,c as f,d as p,f as m,i as h,l as g,n as _,o as v,p as y,r as b,s as x,t as S,u as C}from"./trees.js";import{_ as w,a as T,b as E,c as D,d as ee,f as te,g as ne,h as re,i as O,m as ie,n as ae,o as oe,p as se,r as ce,s as k,t as le,v as ue,y as A}from"./math.js";function de(e){return e?{x:.0265,y:.0265,guard:.0238,bottom:.015,hull:.064}:{x:.0335,y:.033,guard:.0317,bottom:.018,hull:.08}}function et([e,t,n]){let r=Math.PI/180,i=Math.sin(e*r),a=Math.cos(e*r),o=Math.sin(t*r),s=Math.cos(t*r),c=Math.sin(n*r),l=Math.cos(n*r),u=[a*l+i*o*c,-i*l+a*o*c,-s*c],d=[i*s,a*s,o];return[u,d,O(u,d)]}function tt(e,t,n,r){return[e[0]*n+t[0]*r,e[1]*n+t[1]*r,e[2]*n+t[2]*r]}function nt(e,t,n,r,i){let[a,o,s]=e.drone,c=de(t.whoop),l=t.floor,u=!1,d=[0,0,1];if(e.workshop)for(let[e,t,,n,r,c]of i)c>l&&s>=c&&a>=e&&a<=n&&o>=t&&o<=r&&(l=c,u=!0);else if(s-l<.1){let e=k(r,a+.08,o)-k(r,a-.08,o),t=k(r,a,o+.08)-k(r,a,o-.08);d=[-e/.16,-t/.16,1]}if(s-l>.18)return e.drone;let f=Math.abs(T(d,n[0])),p=Math.abs(T(d,n[1])),m=T(d,n[2]),h=c.x*f+c.y*p,g=h+c.guard*Math.hypot(f,p)+.007*Math.abs(m),_=h+c.bottom*m,v=.018*f+.031*p-.022*m,y=Math.max(g,_,v),b=u?Math.max(0,Math.min(1,(c.hull+.08-(s-l))/.08)):0,x=s-b*b*(3-2*b)*Math.max(0,c.hull-y);return[a,o,Math.max(x,l+y)]}function rt(e,t){let n=null,r=1;return(i,a)=>{let o=i.observer;if(!o)return n=null,null;let s=n?.view,c=i.time===void 0||s?.time===void 0?1/60:i.time-s.time+((i.preflight??0)-(s.preflight??0));(!s?.observer||i.epoch!==s.epoch||i.workshop!==s.workshop||i.interior!==s.interior||o.whoop!==s.observer.whoop||c<0||c>.5||o.eye.some((e,t)=>e!==s.observer?.eye[t]))&&(n=null,r=1);let l=et(o.angles),u=nt(i,o,l,e,t),d=tt(u,o.eye,1,-1),f=Math.max(.001,Math.hypot(...d)),p=f<=.001?n?.view.f??[0,1,0]:A(d),m=Math.min(1.38,Math.max(.079,(o.whoop?.177:.206)*(3/f)**.54)),h=n?m+(n.view.tan-m)*Math.exp(-c/.24):m,g=Math.max(h,Math.min(1.55,de(o.whoop).hull/(.32*f))),_=p,v=Math.hypot(_[0],_[1])<1e-4?A([Math.abs(_[2]),0,-_[0]*Math.sign(_[2])]):A([_[1],-_[0],0]),y=[.07,.34,.57,.83];if(n){let e=n.view,t=Math.min(1,Math.max(-1,T(e.f,p))),i=tt(e.f,p,1,-t);if(T(i,i)>1e-12){let e=Math.min(Math.acos(t)*Math.exp(-c/.045),Math.atan(.44*g/Math.max(1,a)));_=tt(p,A(i),Math.cos(e),Math.sin(e))}let s=tt(e.r,_,1,-T(e.r,_));v=A(T(s,s)>1e-9?s:O(_,e.u));let l=Math.hypot(_[0],_[1]);if(l>.012){let e=A([_[1],-_[0],0]),t=O(v,_),n=Math.atan2(T(e,t),T(e,v));Math.abs(n)<3.04&&n!==0&&(r=Math.sign(n));let i=r*Math.min(2.35*c,Math.abs(n)*(1-Math.exp(-c*l*14)));v=tt(v,t,Math.cos(i),Math.sin(i))}let u=e.observer?.shafts;for(let e of[0,1,2,3]){let t=e===0||e===3?-1:1,r=(o.shafts[e]+(u?.[e]??0))*.5,i=n.turns[e]+t*r*c;y[e]=i-Math.floor(i)}}let b=T(i.f,l[1]),x=T(i.f,l[2]),S=Math.hypot(b,x),C=S<1e-8?[1,0]:[b/S,x/S];return n={view:{...i,at:o.eye,f:_,r:v,u:O(v,_),tan:g},centre:u,basis:new Float32Array(l.flat()),turns:y,lens:C}}}var j=0,it=1,M=2,at=3,ot=4,st=8,ct=[[1,-1],[1,1],[-1,-1],[-1,1]],lt=Math.PI*2,ut=0xe9ebe5,dt=0xb9c2c2,en=1383719,N=3161931,tn=7439507,nn=0xdd7937,rn=0xfb5621,an=1490654,on=943998,sn=2305590;function cn(e){let t=de(e),n=[],r=[],i=(e,t,r,i,a=0,o=0)=>(n.push(e[0]/1e3,e[1]/1e3,e[2]/1e3,...t,(r>>16)/255,(r>>8&255)/255,(r&255)/255,i,a,o),n.length/12-1),a=(e,t,n,i)=>{r.push(e,t,i,e,i,n)},o=(e,t,n,o,s,c=j,l=10)=>{let u=[t[0]-e[0],t[1]-e[1],t[2]-e[2]],d=Math.hypot(...u),f=A(u),p=A(O(f,Math.abs(f[2])<.9?[0,0,1]:[1,0,0])),m=O(f,p),h=[-f[0],-f[1],-f[2]],g=i(e,h,s,c),_=i(t,f,s,c);for(let u=0;u<=l;u++){let v=lt*u/l,y=[0,0,0],b=[0,0,0],x=[0,0,0],S=[0,0,0];for(let r of[0,1,2])y[r]=p[r]*Math.cos(v)+m[r]*Math.sin(v),b[r]=e[r]+n*y[r],x[r]=t[r]+o*y[r],S[r]=y[r]+(n-o)*f[r]/d;let C=A(S),w=i(b,C,s,c);i(x,C,s,c),i(b,h,s,c),i(x,f,s,c),u&&(a(w-4,w,w-3,w+1),r.push(g,w+2,w-2,_,w-1,w+3))}},s=(e,t,o=j,s=.6)=>{let c=e=>Math.sign(e)*Math.abs(e)**s,l=(t,n)=>{let[r,i,a,o,s]=e[Math.max(0,Math.min(t,e.length-1))],l=lt*n/24;return[r+o*c(Math.cos(l)),i+s*c(Math.sin(l)),a]},u=n.length/12;for(let n=0;n<e.length;n++)for(let e=0;e<24;e++){let r=l(n,e-1),s=l(n,e+1),c=l(n-1,e),d=l(n+1,e),f=A(O([s[0]-r[0],s[1]-r[1],0],[d[0]-c[0],d[1]-c[1],d[2]-c[2]])),p=i(l(n,e),f,t,o);if(n){let t=u+24*n+(e+1)%24;a(p-24,t-24,p,t)}}for(let n of[0,e.length-1]){let[a,s,c]=e[n],u=[0,0,n===0?-1:1],d=i([a,s,c],u,t,o);for(let e=0;e<=24;e++){let a=i(l(n,e),u,t,o);e&&r.push(d,a-1,a)}}},c=(t,n,r,o)=>{let s=e?1.18:1.84,c=(e,r,o,s,c,l=0,u=36)=>{let d=A([s-r,0,e-o]);for(let f=l;f<=u;f++){let u=lt*f/36,p=Math.cos(u),m=Math.sin(u),h=[d[0]*p,d[0]*m,d[2]],g=i([t+e*p,n+e*m,r],h,c,j);i([t+o*p,n+o*m,s],h,c,j),f>l&&a(g-2,g,g-1,g+1)}},l=e?an:ut;c(r,-o+.65,r,o-.65,l),c(r,o-.65,r-.65,o,l),c(r-.65,o,r-s,o,e?8384511:ut),c(r-s,o,r-s,-o,e?on:N),c(r-s,-o,r-.65,-o,e?an:dt),c(r-.65,-o,r,-o+.65,l),c(r+.05,-o+.85,r+.05,-o+2.45,e?on:tn);let u=n<0?23:5;c(r+.14,-o+1,r+.14,o-.72,n>0?rn:N,u,u+8);for(let e of[u+1,u+3,u+5])c(r+.23,-o+1.95,r+.23,o-1.9,n>0?ut:tn,e,e+1)},l=t.x*1e3,u=t.y*1e3,d=t.guard*1e3,f=e?4.7:6.7,p=e?4.35:6.3,m=f-2.3,h=-1e3*t.bottom;for(let[t,n]of ct){let r=t*l,i=n*u;c(r,i,d,f),o([t*8,n*8,-5],[r,i,-5],e?2.3:3.8,e?1.7:3,e?on:N);for(let a=0;a<3;a++){let s=lt*a/3+t*n*.42,c=[r+Math.cos(s)*(d-.5),i+Math.sin(s)*(d-.5),1-f];o([r,i,-3.5],c,1.55,1,e?an:dt,j,6)}o([r,i,h],[r,i,h+2.9],3.1,3.5,en),o([r,i,h+2.85],[r,i,-5],3.5,p,e?on:dt),o([r,i,-6],[r,i,-1.3],p,p,nn,it,16),o([r,i,-2],[r,i,m],p+.12,p-.22,N,it,16),o([r,i,m],[r,i,m+1.35],p*.66,p*.57,en),o([r,i,m+1.36],[r,i,m+1.84],1.65,1.39,tn,it,6);let a=i+n*d;if(o([r-4.8,a,.65],[r+4.8,a,.65],2.18,2.18,en),o([r-3.8,a+n*1.62,.65],[r+3.8,a+n*1.62,.65],1.42,1.42,n>0?0xcdfff9:0xff2415,at),!e)for(let e of[.68,2.46]){let t=Math.cos(e)*(d-.85),n=Math.sin(e)*(d-.85);o([r-t,i-n,f-.1],[r,i,f+2],.92,.74,dt,j,6),o([r,i,f+2],[r+t,i+n,f-.1],.74,.92,dt,j,6)}}if(e){s([[0,-3,-14.8,7.5,23],[0,-3,-13.1,9,24.5],[0,-3,-7,9,24.5],[0,-3,-6.2,8,24]],N),s([[0,-5,-14.95,9.2,4],[0,-5,-4.8,9.2,4]],rn),s([[0,0,-6,11,15],[0,0,-3,15,17],[0,0,2,14,16]],sn),s([[0,2,0,14.4,17.4],[0,2,7,13.3,17],[0,3,14,10.6,14.1],[0,5,20,7.3,9.1],[0,5,21.5,4.2,6]],rn,st,.78),s([[0,1.8,19.5,5,7.5],[0,2.4,21.2,4.5,7.4],[0,2.5,21.9,3.8,7.1]],N),o([0,-4,21.85],[0,4.5,21.85],.62,.62,an);for(let e of[-1,1])o([e*13,9,0],[e*9.8,6,16],1.88,1.51,N),o([e*13,-9,0],[e*9.8,6,16],2.1,1.45,N),o([e*12.5,3,12],[e*13.3,3,12],1.35,1.35,tn,it,6),o([e*5,-12,6],[e*6,-19,12],1.3,.8,tn,it);o([0,-8,6],[0,-28,20],1.26,.95,en),o([0,-28,20],[0,-36,25],2.25,2.25,N),o([-5,-16,3],[5,-16,3],1.65,1.65,0xff3316,at)}else{s([[0,0,-16,10,26],[0,0,-13,15.2,34],[0,0,-6,18.3,43],[0,0,1,18.7,46]],N),s([[0,-4,-16.5,10,29],[0,-4,-13,12.5,31],[0,-4,-10,13,31]],dt),s([[0,0,0,19,45],[0,0,6,19.5,46],[0,-1,13,16.3,42],[0,-1,18,11,33],[0,0,19.3,7,27]],ut,st),s([[0,-5,18.9,5.4,21],[0,-5,19.7,4.7,19]],N),s([[0,-7,19.7,3.4,15.2],[0,-7,19.88,3.3,15]],rn),o([0,-15,19.84],[0,-15,20.2],2.65,2.65,N,j,16);for(let e=0;e<4;e++)o([0,-7+3.1*e,19.98],[0,-7+3.1*e,20.22],.84,.84,0xbefff3,at);for(let e of[-1,1]){o([e*13,23,5],[e*12,43,0],4.6,3.8,N),o([e*12,43,0],[e*8,43,0],3.72,3.3,tn,it);for(let t=0;t<4;t++)o([e*16.8,-20+t*4,11],[e*18.6,-21+t*4,5],1.28,1.28,en,j,6);o([e*10,-39,-5],[e*15,-44,3],2,1.8,dt)}o([-8,-45,2],[8,-45,2],3.2,3.2,N),o([-6,-47,2],[6,-47,2],1.65,1.65,0xff271d,at),o([0,8,-14],[0,8,-17],5.2,4.35,en),o([0,8,-17],[0,8,-17.4],3.45,3.3,1653585,M)}let g=e?15:45,_=e?11:0,v=e=>[0,g+e,_],y=e?6.4:9.8,b=y*1.13,x=e?5.3:7;s([[0,g-1,_-y,b-2,x-1.6],[0,g-1,_-y+2,b,x],[0,g-1,_+y-2,b,x],[0,g-1,_+y,b-2,x-1.6]],en,10),o(v(2.5),v(6),y,y,N,10,24),o(v(6),v(6.7),y,y*.88,tn,11,24),o(v(6.7),v(7.7),y*.88,y*.84,en,11,24),o(v(7.7),v(8.15),y*.68,y*.65,1324624,12,24),o(v(8.15),v(8.3),y*.41,y*.36,660514,12,24);let S=r.length;for(let[t,[r,o]]of ct.entries()){let s=n.length/12;for(let n of[-1,1])for(let a of[-1,1]){let s=d-(e?2.1:2.65);i([r*l+a*s,o*u+n*s,m],[0,0,1],e?0xf3ebd8:2304306,ot+t,a,n)}a(s,s+1,s+2,s+3)}return{vertices:new Float32Array(n),indices:new Uint16Array(r),opaque:S}}var ln=[1.05,.53],un=.53,dn=`uniform int u_site;`;function er([e,t],n){let r=`const int u_site = ${n};`;return[e.replace(dn,r),t.replace(dn,r)]}var P=`#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
${dn}
`,F=`
uniform vec3 u_sun;
uniform vec3 u_viewOrigin;
uniform int u_weather;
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
  if (u_weather==3) return mix(vec3(0.21,0.272,0.34),vec3(0.51,0.605,0.696),towards*towards);
  if (u_weather==1) return mix(vec3(0.28,0.37,0.46),vec3(0.73,0.77,0.80),towards*towards);
  if (u_weather==2) return mix(vec3(0.66,0.72,0.79),vec3(1.,0.87,0.69),towards*towards);
  if (u_site==1) return mix(vec3(0.52,0.465,0.43),vec3(1.,0.674,0.40),towards*towards);
  if (u_site==2) return mix(vec3(0.39,0.58,0.795),vec3(0.84,0.92,1.02),towards*towards);
  if (u_site==3) return mix(vec3(0.38,0.54,0.63),vec3(1.,0.76,0.58),towards*towards);
  return scene(mix(vec3(0.588, 0.651, 0.694), vec3(0.851, 0.918, 0.957), towards * towards));
}
float vnoise(vec2 p);
// Project a moving cloud field along the sunlight vector. Sky, ground,
// foliage and the sea use one clock, including when a replay is paused.
vec2 cloudUV(vec2 p) {
  return (p-vec2(4.5,1.64)*u_time)*vec2(0.0056,0.0074)+vec2(3.21,4.2);
}
float overcast(vec2 p) {
  return 0.62*vnoise(p)+0.26*vnoise(p*2.15+11.7)+0.12*vnoise(p*4.61-6.1);
}
float transmission(vec3 p) {
  if(u_site==0)return 1.;
  if(u_weather==3)return 0.055;
  if(u_weather==2)return mix(0.42,0.97,smoothstep(0.,85.,p.z));
  vec2 q=cloudUV(p.xy+u_sun.xy*((490.-p.z)/u_sun.z));
  float cloud=overcast(q);
  if(u_weather==1)return 1.-0.945*smoothstep(0.24,0.56,cloud);
  return 1.-0.44*smoothstep(0.48,0.78,cloud);
}
vec3 fogged(vec3 col, vec3 from_eye) {
  float d = length(from_eye);
  float fog = (1.0 - exp(-d / 2100.0)) * (1.0 - 0.45 * clamp(from_eye.z / 160.0, 0.0, 1.0));
  if(u_site!=0) {
    float mist=(u_site==2?0.00089:u_site==1?0.00113:0.00079)*exp(-max(from_eye.z,0.)*0.0013);
    if(u_weather==1)mist+=0.00053;
    if(u_weather==3)mist+=0.0043;
    if(u_weather==2){
      // Integrate an exponential layer along the sightline. Climbing
      // clears the valley, looking back down still sees the trapped mist.
      float k=clamp(from_eye.z/27.,-12.,12.);
      float avg=abs(k)<0.001?1.-0.5*k:(1.-exp(-k))/k;
      vec2 q=(u_viewOrigin.xy+0.58*from_eye.xy-vec2(1.37,0.5)*u_time)*0.024;
      float hanging=0.61+0.72*vnoise(q)+0.23*vnoise(q*3.1);
      mist+=0.020*hanging*exp(-u_viewOrigin.z/27.)*avg;
    }
    fog=1.-exp(-d*mist);
    fog=mix(fog,1.,smoothstep(530.,810.,length(from_eye.xy)));
  }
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
`,tr=`
uniform bool u_wind;
uniform float u_windTime;
vec2 breeze(vec2 en) {
  if (!u_wind) return vec2(0.0);
  float t = u_windTime + dot(en, vec2(0.022, 0.013));
  float along = 1.2 * sin(0.37 * t) + 0.6 * sin(1.13 * t + 1.0);
  float across = 0.5 * sin(0.71 * t + 2.0);
  return vec2(2.82, 1.03) + vec2(0.94, 0.342) * along + vec2(0.342, -0.94) * across;
}`,I=`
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
  if(u_site==1) return vec3(0.65,0.59,0.31);
  if(u_site==2) return vec3(0.396,0.475,0.215);
  if(u_site==3) return vec3(0.427,0.492,0.23);
  vec3 col = u_mean;
  LAYER(u_ortho2, 2)
  LAYER(u_ortho1, 1)
  LAYER(u_ortho0, 0)
  return col;
}
`,L=`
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
`,nr=`
uniform vec4 u_aircraft; // centre, guard radius in metres
uniform mat3 u_body;
float aircraftShadow(vec3 p, vec3 n, float direct) {
  vec3 delta = u_aircraft.xyz - p;
  float above = dot(delta, n);
  if (above <= 0.0 || above >= 14.0) return 1.0;
  float radius = u_aircraft.w;
  float contact = exp(-above * 9.0) * (1.0 - smoothstep(radius, 3.2 * radius + 0.33 * above, length(delta - n * above)));
  float along = dot(delta, u_sun);
  vec3 ray = delta - u_sun * along;
  // The sun is half a degree wide: 9 mm of penumbra for each metre of the way,
  // and what is narrower than its penumbra never hides the whole sun.
  float soft = 0.0018 + 0.0093 * max(0.0, along);
  float primary = 1.0;
  if (direct > 0.001 && along > 0.0 && length(ray) < 3.1 * radius + soft) {
    vec2 axle = radius < 0.025 ? vec2(0.0265) : vec2(0.0335, 0.033);
    float hull = (1.0 - smoothstep(0.55 * radius, 1.35 * radius + soft, length(ray))) * min(1.0, pow(2.2 * radius / soft, 2.0));
    float duct = 0.0;
    for (int i = 0; i < 4; i++) {
      vec2 side = vec2(i < 2 ? 1.0 : -1.0, (i & 1) == 1 ? 1.0 : -1.0);
      vec3 rotor = delta + u_body * vec3(axle * side, 0.0);
      float d = length(rotor - u_sun * dot(rotor, u_sun));
      float guard = (1.0 - smoothstep(0.002, 0.003 + soft, abs(d - radius * 0.88))) * min(1.0, 0.012 / soft);
      float disk = (1.0 - smoothstep(radius * 0.15, radius + soft, d)) * min(1.0, 2.0 * radius / soft);
      duct = max(duct, 0.58 * disk + 0.61 * guard);
    }
    primary -= min(1.0, 1.6 * direct) * (1.0 - smoothstep(7.0, 14.0, above)) * min(0.78, max(hull, duct));
  }
  return primary * (1.0 - 0.63 * contact);
}
`,rr=`${P}
out vec2 ndc;
void main() {
  ndc = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
  gl_Position = vec4(ndc, 1.0, 1.0);
}`,ir=`${P}${F}
float cloudBank(vec2 p) {
  mat2 rotate = mat2(1.7,1.15,-1.15,1.7);
  float cover = 0.0;
  float weight = 0.54;
  for (int i=0;i<6;i++) {
    cover += weight * vnoise(p);
    p = rotate*p+13.27;
    weight *= 0.51;
  }
  return cover;
}
vec3 skyLight(vec3 d) {
  float cosine = clamp(dot(d,u_sun),0.,1.);
  vec3 horizon = haze(d);
  vec3 high = u_site==1 ? vec3(0.068,0.158,0.253) :
    u_site==2 ? vec3(0.042,0.16,0.36) : vec3(0.057,0.17,0.32);
  vec3 blue = mix(horizon,high,1.-exp(-max(d.z,0.)*4.4));
  vec3 gold = u_site==2?vec3(1.,0.96,0.87):vec3(1.,0.73,0.45);
  blue += gold*(0.14*pow(cosine,6.)+0.58*pow(cosine,80.));
  vec2 slope=d.xy/max(0.065,d.z);
  vec2 p=cloudUV(u_viewOrigin.xy+slope*(490.-u_viewOrigin.z));
  float body=cloudBank(p);
  float lip=cloudBank(p+u_sun.xy*0.095);
  float silver=clamp(0.47+3.4*(body-lip)+0.4*cosine,0.,1.);
  if(u_weather==3){
    float storm=cloudBank(p*1.78+u_time*0.016);
    vec3 scud=mix(vec3(0.038,0.057,0.093),horizon,clamp(0.82+0.41*silver-0.8*storm-0.42*body,0.,1.));
    return mix(horizon,scud,smoothstep(0.,0.27,d.z));
  }
  if(u_weather==1){
    float lower=cloudBank(p*1.52-vec2(0.021*u_time,22.0));
    vec3 lead=mix(vec3(0.054,0.076,0.12),vec3(0.48,0.53,0.61),clamp(silver+0.32-0.8*lower,0.,1.));
    float lightwell=smoothstep(0.37,0.69,1.-0.68*body-0.32*lower);
    vec3 glow=vec3(0.79,0.75,0.67)*(0.65+0.77*pow(cosine,15.));
    return mix(horizon,mix(lead,glow,lightwell*lightwell),smoothstep(0.,0.24,d.z));
  }
  // Look through three cross sections of the same cumulus. Shear and
  // parallax separate the lit tops from their broader, darker bases.
  vec2 rise=vec2(0.0056,0.0074)*slope;
  float mid=cloudBank(p+rise*19.+vec2(0.037,0.018));
  float top=cloudBank(p+rise*43.+vec2(0.073,0.036));
  float base=0.57*body+0.43*overcast(p);
  float cover=u_site==1?0.54:0.495;
  float deck=smoothstep(cover,cover+0.21,base);
  float core=smoothstep(cover+0.028,cover+0.18,mid);
  float head=smoothstep(cover+0.11,cover+0.24,top);
  float bank=1.-(1.-deck)*(1.-core)*(1.-head);
  vec3 shadow=blue*0.39+vec3(0.123,0.138,0.18);
  float scatter=pow(cosine,14.)*0.57;
  vec3 cap=gold*(1.14+scatter+0.51*head);
  vec3 cloud=mix(shadow,cap,clamp(0.93-0.65*deck+0.67*(silver-0.46)-0.25*core,0.,1.));
  vec3 col=mix(blue,cloud,bank*smoothstep(0.025,0.25,d.z));
  if(u_weather==2){
    float lid=exp(-0.54*exp(-u_viewOrigin.z/27.)/max(0.017,d.z));
    col=mix(horizon,col,lid);
    gold*=0.22+0.46*lid;
  }
  float arc=length(d-u_sun);
  return col+gold*(1.-0.68*bank)*(3.*exp(-arc*47.) + 12.*(1.-smoothstep(0.004,0.006,arc)));
}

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
  color = vec4(screen(u_site==0 ? scene(dome(at)) : skyLight(dir)), 0.0);
}`,ar=`
// Low grass holds on between the wheels, and then beyond the edge.
float verge(float road) {
  return max(smoothstep(1.18, 2.1, road), 0.42 * (1.0 - smoothstep(0.22, 0.46, road)));
}
float lane(vec2 p) {
  float n = p.y;
  return p.x + 15.1 + 0.279 * n - 2.27 * smoothstep(10.0, 35.0, n) + 4.3 * smoothstep(48.0, 68.0, n)
    - 0.42 * sin(0.29 * n + 0.42);
}
float track(vec2 p) {
  if(u_site!=0)return 9.;
  return abs(lane(p)) + 8.0 * smoothstep(47.0, 60.0, abs(p.y - 19.0));
}`,or=`
const float TALL = ${un.toFixed(4)};
// What is dark on the photo is a bush and its shadow: under the ones that stand here it
// is shade, and without one, low growth. Never a hole.
vec3 soil(vec3 mosaic) {
  return linear(mix(mosaic, vec3(0.45, 0.46, 0.38), 0.62 * (1.0 - smoothstep(0.30, 0.47, mosaic.g))));
}
// How grass does at a point: how tall in that patch, a stride or two across, how likely to
// take, and none on the mat or under the wheels.
vec3 turf(vec2 en, float green, float road) {
  float clump = vnoise(en * 0.62);
  if (u_site!=0) clump=0.44*clump+0.37*vnoise(en*0.27)+0.19*vnoise(en*1.72);
  if (u_site==1) return vec3(0.81,clump*1.42-0.974,smoothstep(2.4,3.0,length(en)));
  if (u_site==3 && height(en)<-4.1) return vec3(0.);
  if (u_site==2 && height(en)>45.) return vec3(0.);
  if(u_site!=0) return vec3(0.24+1.57*clump, 2.71*clump-1.11, smoothstep(2.31, 2.67, length(en)));
  return vec3(0.54 + 0.83 * clump, 1.5 * clump + 0.64 * (1.0 - smoothstep(0.53, 0.75, green)) - 0.92,
    smoothstep(2.31, 2.7, length(en)) * verge(road));
}
float cover(vec3 turf, float luck) {
  float c = smoothstep(0.08, 0.48, 0.6 * luck + turf.y);
  return c * step(0.3, c) * turf.z;
}
// The tuft of a cell: where it stands and its dice. Then, how tall it is.
vec4 tuft(vec2 cell, float pace) {
  vec2 dice = vec2(hash21(cell), hash21(cell + 17.0));
  return vec4((cell + (dice - 0.5) * (u_site==0?0.76:1.26)) * pace, dice);
}
float grown(vec2 cell, float pace, float dice, vec3 turf) {
  return pace * (0.24 + 0.40 * dice * dice) * turf.x * cover(turf, hash21(cell + 8.0));
}`,sr=`${P}${I}
layout(location = 0) in vec2 a_xy;
uniform mat4 u_vp;
uniform vec2 u_origin;
layout(location = 1) in vec2 a_tile;
out vec3 v_world;
out vec3 v_normal;
void main() {
  vec2 en = u_origin + a_xy;
  if(u_site!=0) en+=a_tile;
  if (u_site!=0) {
    // All vertices coincide with actual height samples, even at the horizon.
    ivec2 last=textureSize(u_heights,0)-1;
    ivec2 a=ivec2(round((en-u_grid.xy)/u_grid.z));
    float z=texelFetch(u_heights,clamp(a,ivec2(0),last),0).r;
    float east=texelFetch(u_heights,clamp(a+ivec2(1,0),ivec2(0),last),0).r;
    float west=texelFetch(u_heights,clamp(a-ivec2(1,0),ivec2(0),last),0).r;
    float north=texelFetch(u_heights,clamp(a+ivec2(0,1),ivec2(0),last),0).r;
    float south=texelFetch(u_heights,clamp(a-ivec2(0,1),ivec2(0),last),0).r;
    v_world=vec3(en,z);
    v_normal=vec3((west-east)/(2.*u_grid.z),(south-north)/(2.*u_grid.z),1.);
    gl_Position=u_vp*vec4(v_world,1.);
    return;
  }
  float d = max(u_grid.z, 0.5);
  float dx = (height(en + vec2(d, 0.0)) - height(en - vec2(d, 0.0))) / (2.0 * d);
  float dy = (height(en + vec2(0.0, d)) - height(en - vec2(0.0, d))) / (2.0 * d);
  v_world = vec3(en, height(en));
  v_normal = vec3(-dx, -dy, 1.0);
  gl_Position = u_vp * vec4(v_world, 1.0);
}`,cr=`${P}${F}${tr}${I}${L}${ar}${or}${nr}
uniform sampler2D u_detail;
uniform sampler2D u_meadow;
uniform sampler2D u_relief;
uniform vec4 u_straw; // mean of the meadow
const float MEADOW_M = ${b.toFixed(2)};
const float RELIEF_M = ${h.toFixed(2)};
in vec3 v_world;
in vec3 v_normal;
out vec4 color;
uniform vec3 u_eye;
uniform vec3 u_walker; // east, north, present
// What the hiker takes from the sun and from the sky. The outline is that of anybody
// with a pack and a hat: which way they face and which foot goes ahead is not known here.
vec2 walkerShadow(vec3 p) {
  vec2 to = u_walker.xy - p.xy;
  if (dot(to, to) > 16.0) return vec2(0.0);
  float along = dot(to, u_sun.xy) / dot(u_sun.xy, u_sun.xy);
  float up = p.z + along * u_sun.z - height(u_walker.xy);
  float aside = length(to - along * u_sun.xy);
  float edge = max(aside - 0.15 - 0.11 * smoothstep(0.70, 0.95, up) + 0.20 * smoothstep(1.36, 1.54, up), up - 1.6);
  // The brim lies flat: along the ray of the sun it reaches as far up and down as this.
  float brim = 0.16 * u_sun.z / length(u_sun.xy);
  edge = min(edge, 0.16 * length(vec2(aside / 0.16, (up - 1.66) / brim)) - 0.16);
  // The sun is half a degree wide, and the legs let part of it through as they swing.
  float soft = 0.025 + 0.0047 * max(along, 0.0);
  float body = (1.0 - smoothstep(-soft, soft, edge)) * smoothstep(-0.12, 0.03, up)
    * mix(0.72, 1.0, smoothstep(0.35, 0.85, up));
  return vec2(body, exp(-9.0 * dot(to, to)));
}
// Averaged over the pixel. At a grazing angle it is metres long, and a single
// lookup would draw the gaps between the leaves as a comb.

// Face-space grain keeps a steep cliff from inheriting stretched topsoil.
vec3 stone(vec3 p, vec3 norm, out vec3 perturb, out float frost) {
  vec2 wall=vec2(dot(p.xy,vec2(0.77,-0.62)),p.z+0.064*p.x);
  // Cut across an oblique plane, continuous around spurs.
  vec2 faceUV=mat2(0.86,-0.51,0.51,0.86)*p.xy+vec2(-0.31,0.74)*p.z;
  vec2 faultUV=faceUV*vec2(0.36,0.29);
  float shear=vnoise(faultUV*0.59+17.3);
  float splinter=vnoise(faultUV*vec2(2.31,3.72)+shear*0.85);
  float cut=vnoise(faultUV+0.65*shear+0.27*splinter);
  float fissure=cut-0.42+0.17*(splinter-0.5);
  float bevel=smoothstep(0.,0.073,abs(fissure));
  float upright=smoothstep(0.5,0.94,norm.z);
  vec2 bed=vec2(p.x+p.y*0.32,p.y-p.x*0.29);
  vec2 q=wall+vec2(1.,0.4)*(vnoise(wall*0.24)-0.5)+0.26*faceUV;
  vec4 a=texture(u_detail,q*vec2(0.033,0.062))-0.5;
  vec4 b=texture(u_detail,q*vec2(0.17,0.26))-0.5;
  vec4 c=texture(u_detail,bed*0.104)-0.5;
  vec4 rough=mix(0.68*a+0.5*b,c,upright);
  float fault=vnoise(bed*0.058+0.016*p.z)-0.5;
  float wear=vnoise(wall*vec2(0.19,0.85)+fault)+rough.x*0.52;
  float vein=wall.y + fault*1.95 + rough.r*0.45 + 0.21*wear + 0.35*(cut-0.5);
  if(u_site!=1) vein=dot(wall,vec2(0.52,0.33))+1.4*wear+fault;
  float strata=0.5+0.5*sin(vein*1.33+sin(vein*0.57)*0.84);
  // Fractured granite and sea cliffs have faults instead of regular bedding.
  if(u_site!=1) strata=vnoise(bed*0.48+fault+rough.xy);
  float split=1.-smoothstep(0.04,0.19,abs(sin(vein*3.1+wear*0.42)));
  split*=1.-smoothstep(0.07,0.65,fwidth(vein));
  float fracture=abs(vnoise(wall*vec2(0.36,0.089)+0.16*wear)-0.52);
  float scar=(1.-smoothstep(0.,0.076,fracture))*(1.-upright);
  float grain=clamp(1.+rough.r*1.42+rough.g*0.66+0.29*(wear-0.5)-(u_site==1?0.21:0.03)*split-0.37*scar,0.27,1.53);
  perturb=vec3(rough.rb*0.78,rough.g+(u_site==1?0.073:0.0)*(strata-split)*(1.-upright));
  float chipped=(0.69+0.31*bevel)*(0.55*shear+0.39*splinter+0.42*cut+0.34);
  float exposed=(1.-0.74*upright)*(1.-smoothstep(0.17,0.65,fwidth(fissure)));
  grain*=mix(1.,chipped,exposed);
  // Paired laminae with a dark lip on the underside of each break.
  vec3 chip=vec3(splinter-0.5,cut-0.5,shear-0.5);
  perturb+=exposed*(0.66*chip + vec3(0.26,-0.24,0.32)*(smoothstep(-0.10,0.10,fissure)-0.5));
  frost=0.;
  if (u_site==1) {
    vec3 clay = mix(vec3(0.31,0.066,0.029),vec3(0.63,0.207,0.074),strata*0.65+0.25+fault*0.31);
    float chalk = smoothstep(0.58,0.87,sin(vein*0.48+fault)+0.17*wear);
    clay = mix(clay,vec3(0.74,0.405,0.20),0.49*chalk);
    return clay*grain;
  }
  vec3 rock=mix(vec3(0.054,0.062,0.069),vec3(0.34,0.292,0.256),
    smoothstep(0.15,0.88,wear*0.57+strata*0.15+fault+0.17));
  if (u_site==2) {
    float face=norm.z+fault*0.21+rough.r*0.37+dot(norm.xy,vec2(-0.15,0.12));
    frost=smoothstep(0.57,0.81,face+clamp((p.z-102.)*0.008,-0.76,0.68)+0.34*(cut-0.5));
    rock=mix(rock*grain,vec3(0.82,0.865,0.92)*(0.91+0.073*grain),frost);
    perturb*=1.-0.89*frost;
    return rock;
  }
  return (rock*1.26+vec3(0.074,0.061,0.043))*grain;
}

// Intersect the disturbed view ray with the same elevation sheet as the
// camera. The widening footprint softens the ridge at glancing angles.
float reflectedCoast(vec2 en,vec3 ray,float phase) {
  vec2 texels=vec2(textureSize(u_heights,0));
  vec2 start=(en-u_grid.xy)/u_grid.z+0.5;
  float t=2.2+phase;
  float cover=0.;
  float rise=max(0.028,ray.z);
  for(int i=0;i<13;i++){
    vec2 uv=(start+ray.xy*(t/u_grid.z))/texels;
    float dz=textureLod(u_heights,uv,0.).x+7.5-t*rise;
    cover=max(cover,smoothstep(0.,1.15+0.062*t,dz)*(1.-smoothstep(135.,360.,t)));
    t=t*1.39+0.69;
  }
  return cover;
}

// A moving cross sea. Depth is baked before clipping to the water surface,
// giving each skerry its own turquoise shelf and broken foam collar.
vec3 sea(vec2 en,vec4 relief,vec3 ray) {
  vec2 p=mat2(0.85,0.52,-0.52,0.85)*en;
  vec2 flow=vec2(0.097,0.039)*u_time;
  float reach=length(ray);
  float calm=smoothstep(37.,312.,reach);
  p.y+=4.*vnoise(p*0.037+flow*0.28);
  p.x+=2.*vnoise(p*0.15-flow*0.14);
  vec2 chop=texture(u_relief,p*vec2(0.018,0.056)+flow*0.32).xy-0.5;
  vec2 ripple=texture(u_relief,p.yx*vec2(0.09,0.23)-flow*0.8).xy-0.5;
  // Intersecting groups break up periodic bands at grazing angles.
  float drift=vnoise(en*0.061+flow*0.21);
  float swell=0.56*sin(p.y*1.66+1.23*sin(p.x*0.59)+7.*vnoise(p*0.125)+u_time*1.1);
  swell+=0.44*sin(dot(en,vec2(0.85,-0.39))+drift*13.+u_time*1.48);
  if(u_weather==3 && reach<35.){
    vec2 grid=en*2.7;
    vec2 offset=fract(grid)-0.5;
    float phase=fract(u_time*2.32+hash21(floor(grid)));
    float ring=length(offset)-phase*0.47;
    ripple+=offset*exp(-670.*ring*ring)*(1.-phase)*1.58;
  }
  vec3 wave=normalize(vec3((chop*0.82+ripple*0.31+vec2(0.021,0.043)*swell)*(1.-calm*0.87),1.));
  vec3 look=normalize(ray);
  float graz=1.-max(0.,dot(wave,-look));
  float fresnel=0.04+0.77*pow(clamp(graz,0.,1.),5.);
  vec3 reflection=reflect(look,wave);
  float sun=clamp(dot(reflection,u_sun),0.,1.);
  vec3 shallow=vec3(0.028,0.41,0.345);
  vec3 deep=vec3(0.008,0.072,0.108);
  vec3 water=mix(shallow,deep,smoothstep(0.,0.86,relief.a+0.11*chop.x+0.15*(drift-0.5)));
  vec3 sky=mix(haze(reflection),vec3(0.048,0.22,0.39),smoothstep(0.,0.76,reflection.z));
  float coast=reflectedCoast(en,reflection,0.76*swell);
  float daylight=transmission(vec3(en,-7.5));
  if(u_weather!=0)sky=mix(sky,haze(reflection),0.69);
  sky=mix(sky,vec3(0.057,0.074,0.088),coast*0.89);
  water*=1.-0.38*coast;
  sun*=1.-0.033*coast;
  vec3 glint=vec3(1.,0.83,0.58)*(pow(sun,110.)*0.49+pow(sun,1250.)*7.);
  float surge=relief.a*41.+swell*0.55-u_time*1.36+3.8*chop.x;
  float streak=smoothstep(0.52,0.97,cos(surge)+ripple.x*2.9);
  float foam=(1.-smoothstep(0.,0.39,relief.a))*(0.16+0.75*streak);
  float lace=vnoise(p*1.73-flow+3.1*chop);
  foam*=smoothstep(0.14,0.69,lace+0.23*streak+0.14*swell+0.09);
  water*=0.46+0.54*daylight;
  glint*=daylight*daylight;
  foam*=0.6+0.4*daylight;
  return mix((mix(water,sky,fresnel)+glint*relief.r)*(0.6+0.4*relief.r),vec3(0.81,0.94,0.94),foam);
}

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
  vec4 lying = mix(texture(u_meadow, en / MEADOW_M), texture(u_meadow, mat2(0.47, -0.62, 0.62, 0.47) * en / MEADOW_M), which);
  vec3 straw = lying.rgb / u_straw.rgb;
  vec4 detail = texture(u_detail, en * vec2(0.185, -0.185)) - 0.5;
  vec4 fleck = texture(u_detail, mat2(0.52, 0.22, 0.22, -0.52) * en) - 0.5;
  float grit = detail.r * 0.61 + fleck.a * 0.47;
  float gravel = grit + detail.g * 1.48 + fleck.g * 1.16;
  // Sand and chaff, for a lens at the height of a hand.
  float near = 1.0 - smoothstep(0.0011, 0.0042, footprint);
  if (near > 0.0) {
    vec4 sand = textureLod(u_detail, en * vec2(2.9, -2.9), log2(max(1.0, footprint * 1485.0))) - 0.5;
    grit += near * (0.50 * sand.r + 0.34 * sand.b);
    gravel += near * (0.72 * sand.r + 1.5 * sand.g);
  }

  // The photo says what grows where; the materials, what it looks like up close.
  // Beaten earth is the only thing on it brighter than straw.
  float bare = smoothstep(0.535, 0.70, mosaic.g + 0.10 * dry);
  float worn = smoothstep(0.52, 0.80, 0.5 + 0.55 * dry + 0.42 * (0.5 - tussock)) * (1.0 - bare);
  float road = track(en);
  float wheel = road - 0.89 + 0.10 * (tussock - 0.5) + 0.12 * dry;
  float path = (1.0 - smoothstep(1.14, 2.20, road + 0.35 * lie.a)) * smoothstep(0.48, 0.71, mosaic.g);
  // Tyres leave two shallow troughs of fine dust, with the gravel pushed to their
  // sides. Between them the track keeps its stones and a little grass.
  float rut = exp(-wheel * wheel * 34.0) * path;
  float kerb = exp(-pow(abs(wheel) - 0.27, 2.0) * 160.0) * path;
  float crest = (1.0 - smoothstep(0.10, 0.56, road)) * path;

  vec3 ground = soil(mosaic);
  vec3 pasture = ground * mix(vec3(1.14, 1.03, 0.83), vec3(1.03, 1.03, 0.76), smoothstep(0.02, 0.34, -dry));
  pasture *= mix(vec3(1.0), straw, 0.86) * (1.0 + 0.30 * dry + 0.62 * (tussock - 0.5)) * (1.0 + 0.55 * grit);
  gravel *= 1.0 - 0.62 * rut + 0.55 * kerb;
  vec3 earth = ground * vec3(1.10, 0.99, 0.86) * max(0.2, 1.0 + 0.72 * gravel) * (1.0 + 0.16 * dry);
  // Straw lies on the earth, so where both meet the earth shows through its gaps (Andersson, 2007).
  float open = max(bare, 0.62 * worn) * (1.0 - 0.34 * crest);
  open = clamp(open - 3.2 * open * (1.0 - open) * (lying.a - u_straw.a), 0.0, 1.0);
  vec3 albedo = mix(pasture, earth, open);
  albedo *= 1.0 - 0.17 * rut - 0.07 * kerb - 0.10 * crest;
  vec3 bumps = vec3((lie.xy - 0.5) * 2.1 + mat2(0.93, -0.37, 0.37, 0.93) * (roll.xy - 0.5) * 1.1, 0.0)
    * (1.0 - 0.72 * max(bare, path));
  // The walls of the troughs, 4 cm deep. The track runs a little west of north.
  bumps.xy -= vec2(0.963, 0.269) * sign(lane(en)) * wheel * rut * 2.7;
  // The low grass shades the ground it stands on, and every tuft its foot and, away
  // from the sun, as far as it is tall.
  float shaded = 0.0;
  if (dist < 22.0) {
    vec3 grass = turf(en, mosaic.g, road);
    vec2 away = normalize(-u_sun.xy);
    vec2 at = en / TALL - 0.17 * away;
    vec2 cell = floor(at + 0.5);
    vec4 root = tuft(cell, TALL);
    float tall = grown(cell, TALL, root.w, grass);
    vec2 q = en - root.xy;
    q -= away * clamp(dot(q, away), 0.0, 0.8 * tall);
    vec2 inside = abs(at - cell);
    shaded = (1.0 - smoothstep(0.08, 0.42, length(q) / max(tall, 0.01)))
      * step(0.01, tall) * (1.0 - smoothstep(0.40, 0.5, max(inside.x, inside.y)))
      * (1.0 - smoothstep(14.0, 22.0, dist)) * (1.0 - smoothstep(0.62, 0.90, -ray.z / dist));
    shaded = max(shaded, 0.45 * cover(grass, 0.5) * (1.0 - smoothstep(5.0, 9.0, dist)));
  }


  vec4 rockMap=texture(u_ortho0,(vec2(0.5)+(en-u_grid.xy)/u_grid.z)/vec2(textureSize(u_ortho0,0)));
  vec3 slope=normalize(v_normal);
  float frost=0.;
  if (u_site!=0) {
    if (u_site==3 && v_world.z < -6.5) {
      // Interpolate the depth under the breakers. Using a clipped triangle
      // alone would cut a sawtooth along steep headlands.
      float beach=min(height(en),v_world.z)+7.5;
      float swash=0.16+0.12*sin(u_time*1.35+en.y*0.49)+0.085*dry;
      float wet=beach-rockMap.a*(255./21.);
      if (wet<max(0.01,swash) && beach<0.92) {
        vec3 surf=sea(en,rockMap,ray);
        float crest=smoothstep(swash-0.71,swash,wet);
        surf=mix(surf,vec3(0.79,0.87,0.85),crest*clamp(0.54+1.93*grit,0.,1.));
        color=vec4(screen(fogged(surf,ray)),1.);
        return;
      }
    }
    vec3 gritNormal;
    vec3 rock=stone(v_world,slope,gritNormal,frost);
    float rugged=1.-smoothstep(0.56,0.92,slope.z+0.21*dry+grit*0.46+0.17*(rockMap.b-0.5));
    float patchiness=0.58*vnoise(en*0.051+rockMap.b)+0.42*vnoise(en*0.23+rockMap.b);
    if(u_site==1){
      float easterly=sin(1.64*en.x+0.46*en.y+dry*4.);
      vec3 sand=mix(vec3(0.32,0.128,0.042),vec3(0.715,0.41,0.176),patchiness*0.62+0.23+grit);
      albedo=sand*max(0.34,1.+gravel*1.09+0.42*dry+0.043*easterly);
      // Wind-packed clay with a winding wash of rounded, lighter gravel.
      float bend=en.x+16.*sin(en.y*0.036)+0.18*en.y;
      float wash=abs(bend-3.1+3.*sin(0.21*en.y)+4.*(patchiness-0.5)+dry*0.86);
      float wornBed=(1.-smoothstep(0.5,2.4,wash+grit))*(1.-smoothstep(1.0,4.,v_world.z));
      vec3 scree=mix(vec3(0.225,0.14,0.092),vec3(0.72,0.53,0.31),clamp(0.58+2.6*gravel+0.48*dry,0.,1.));
      albedo=mix(albedo,scree*(0.78+0.22*smoothstep(0.09,0.7,wash)),0.80*wornBed);
      rugged=max(rugged,smoothstep(1.,9.,v_world.z)*0.64);
      bumps*=0.36;
    }else{
      vec3 turfColour=mix(vec3(0.078,0.13,0.032),vec3(0.29,0.258,0.078),patchiness);
      // Local streaks of damp soil and straw follow the slope.
      float marsh=smoothstep(0.39,0.70,patchiness+dry*0.19+0.08*rockMap.b);
      if(u_site==2)turfColour=mix(vec3(0.038,0.103,0.034),vec3(0.33,0.283,0.113),marsh);
      else turfColour*=mix(vec3(0.65,0.78,0.79),vec3(1.20,1.06,0.99),marsh);
      albedo=turfColour*mix(vec3(1.),straw,0.70)*max(0.36,1.+0.60*dry+grit+0.39*(tussock-0.5));
      if(u_site==2)rugged=max(rugged,smoothstep(20.,72.,v_world.z+patchiness*22.+grit*18.));
      if(u_site==3){
        float shore=(1.-smoothstep(-6.9,-4.5,v_world.z+0.56*dry))*smoothstep(0.66,0.925,slope.z);
        albedo=mix(albedo,vec3(0.67,0.51,0.32)*(0.90+gravel+0.24*dry),shore);
        rock*=mix(0.36,1.,smoothstep(-7.45,-6.,v_world.z+0.2*grit));
      }
    }
    albedo=mix(albedo,rock,rugged);
    bumps=mix(bumps,gritNormal,rugged);
    // Close-range talus and alluvial gravel. The lit lip, core and soft
    // shadow share a hash in world space so they remain fixed as we turn.
    if(dist<45. && slope.z>0.63){
      float scatter=smoothstep(2.42,3.8,length(en))*(1.-smoothstep(26.,45.,dist));
      float gravelly=(u_site==1?0.50:0.155)*smoothstep(0.27,0.67,vnoise(en*0.38)+dry);
      for(int layer=0;layer<2;layer++){
        vec2 st=(layer==0?mat2(0.83,0.54,-0.54,0.83):mat2(0.39,-0.92,0.92,0.39))*en*(layer==0?1.54:6.11);
        vec2 tile=floor(st);
        float luck=hash21(tile+23.1);
        vec2 q=fract(st)-0.5+(vec2(hash21(tile-2.7),hash21(tile+1.9))-0.5)*0.45;
        vec2 pt=(layer==0?mat2(0.83,-0.54,0.54,0.83):mat2(0.39,0.92,-0.92,0.39))*q;
        float radius=(0.056+0.113*luck)*(layer==0?0.97:1.27);
        vec2 p=pt/radius;
        float edge=max(length(vec2(p.x,p.y*1.29)),1.18*abs(p.x+0.33*p.y))+0.43*grit;
        float visible=1.-smoothstep(0.35,1.6,footprint*(layer==0?6.:25.));
        float mask=visible*scatter*smoothstep(1.-gravelly-0.16,1.-gravelly+0.16,luck+0.36*dry);
        float aa=clamp(footprint*(layer==0?8.:27.),0.04,1.);
        float pebble=mask*(1.-smoothstep(1.-aa,1.+aa,edge));
        vec2 shadow=p+u_sun.xy*0.55;
        albedo*=1.-mask*0.41*(1.-smoothstep(0.7,1.58,length(shadow)));
        vec3 mineral=mix(vec3(0.083,0.062,0.046),vec3(0.48,0.38,0.23),hash21(tile+5.23));
        albedo=mix(albedo,mineral*(0.62+0.39*smoothstep(-0.9,0.61,dot(p,u_sun.xy))),pebble);
        bumps=mix(bumps,vec3(p*0.91,0.),pebble);
      }
    }
    shaded*=1.-rugged;
    albedo*=rockMap.g;
  }

  // The take-off pad, 2.3 m, as the core draws it.
  float home = length(en);
  // The wind has blown straw over its hem, which stands a finger off the ground.
  float hem = home - 2.27 + 0.09 * max(0.0, lying.a - 0.5);
  if (hem < 0.12) {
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
    albedo *= 1.0 - 0.55 * exp(-34.0 * max(hem, 0.0));
    albedo = mix(albedo, pad, 1.0 - smoothstep(-0.6 * footprint - 0.001, 0.6 * footprint + 0.001, hem));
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
  vec2 hiker = u_walker.z > 0.5 ? walkerShadow(v_world) : vec2(0.0);
  // The blades of the fringe do not know about it and stay sunlit: under them, a lighter shadow.
  hiker.x *= 1.0 - 0.3 * (1.0 - smoothstep(6.9, 10.3, dist)) * (1.0 - smoothstep(0.32, 0.64, -ray.z / dist));
  sun *= 1.0 - hiker.x;
  // Straight down the sun every blade hides its own shadow: the bright patch
  // that follows the shadow of a drone.
  float behind = max(dot(ray / dist, -u_sun), 0.0);
  vec3 light = (SKYLIGHT * (1.0 - 0.48 * shade)
      + SUNSHINE * sun * (1.0 - 0.23 * shade) * (0.94 + 0.30 * pow(behind, 14.0)))
    * (1.0 - 0.94 * contact);

  if(u_site!=0){
    vec3 fill=u_site==1?vec3(0.31,0.255,0.265):vec3(0.191,0.267,0.397);
    vec3 key=u_site==2?vec3(1.44,1.30,1.16):vec3(1.79,1.21,0.75);
    float beam=rockMap.r*sun*transmission(v_world);
    if(u_weather==1)fill=vec3(0.28,0.348,0.435);
    if(u_weather==2)fill=vec3(0.30,0.33,0.37);
    if(u_weather==3)fill=vec3(0.34,0.413,0.50);
    light=(fill*(0.78+0.22*n.z)*(1.-0.51*shade)+key*beam)*(1.-0.94*contact);
    if(u_weather==3){
      float wet=(1.-frost)*smoothstep(2.35,3.0,home);
      float pool=smoothstep(0.963,1.,slope.z)*smoothstep(0.49,0.69,0.57*vnoise(en*0.97)+0.43*vnoise(en*0.31)+0.18*dry);
      vec3 mirror=reflect(ray/dist,normalize(mix(n,slope,0.79*pool)));
      float gleam=pow(1.-clamp(dot(n,-ray/dist),0.,1.),3.);
      albedo*=1.-wet*(0.29+0.14*pool);
      float spec=(0.026+0.27*pool)*(0.18+0.82*gleam)*smoothstep(-0.02,0.21,mirror.z);
      albedo+=wet*spec*(1.-shade*0.87)*vec3(0.51,0.61,0.69);
    }
    light+=frost*beam*0.4*pow(max(0.,dot(normalize(u_sun-ray/dist),n)),30.);
  }
  light *= aircraftShadow(v_world, n, sun) * (1.0 - 0.42 * shaded) * (1.0 - 0.3 * hiker.y);
  color = vec4(screen(fogged(albedo * light, v_world - u_eye)), gl_FragCoord.w/(1.+gl_FragCoord.w));
}`,lr=`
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
`,ur=`${P}${lr}
uniform float u_time;
${tr}
uniform mat4 u_vp;
uniform ivec2 u_sheet; // first quarter of the sheet of leaves, and how many
out vec3 v_world;
out vec3 v_normal;
out vec3 v_grown;
out vec2 v_leaf;
flat out float v_part;
out float v_open;
flat out vec3 v_tone;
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
  // No two trees are the same green, and in each the young sprays are paler and yellower.
  v_tone = (0.84 + 0.32 * fract(i_shape.w * 25.71))
    * mix(vec3(0.82, 0.86, 0.92), vec3(1.22, 1.14, 0.90), fract(float(spray) * 0.618));
  if (u_site==2 && a_part.x>1.5){
    float r=fract(i_shape.w*63.34);
    v_tone*=mix(vec3(0.34,0.72,0.76),vec3(0.97,1.04,0.90),r);
  }
  gl_Position = u_vp * vec4(v_world, 1.0);
}`,dr=`
in vec3 v_world;
in vec3 v_normal;
in vec3 v_grown;
in vec2 v_leaf;
flat in float v_part;
in float v_open;
flat in vec3 v_tone;
uniform vec3 u_heart;
uniform sampler2D u_bark;
uniform sampler2D u_leaves;
const float BARK_M = ${_.toFixed(2)};
// Reflectance of bark, of a leaf or of the shade between two, and the relief of
// the bark. The gaps between leaves come out of the coverage.
vec4 surface(vec3 eye, inout float coverage) {
  float footprint = max(length(dFdx(v_world)), length(dFdy(v_world)));
  if (v_part < 0.5) {
    // Bark from the two sides that face each stretch of trunk, with paler lichen in patches.
    vec2 side = abs(v_normal.xy);
    float wood = mix(texture(u_bark, v_world.xz / BARK_M).r, texture(u_bark, v_world.yz / BARK_M + 0.37).r,
      smoothstep(0.4, 0.6, side.x / (side.x + side.y + 1e-4)));
    float patches = vnoise(vec2(dot(v_world.xy, vec2(2.3, 2.7)), v_world.z * 2.4));
    vec3 tint = mix(vec3(0.395, 0.355, 0.31), vec3(0.47, 0.465, 0.42), smoothstep(0.5, 0.85, patches));
    return vec4(linear(tint) * wood * 1.6, 1.5 * (wood - 0.6));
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
`,ei=`
float facing(vec3 n) { return clamp(0.22 + 0.78 * dot(n, u_sun), 0.0, 1.0); }
vec3 shine(vec3 n, float direct, float open) {
  // What reaches the inside of a crown has been through other leaves: it is no longer blue.
  vec3 ambient = mix(vec3(0.185, 0.165, 0.125), vec3(0.36, 0.45, 0.60) * mix(vec3(1.06, 1.0, 0.70), vec3(1.0), open), 0.5 + 0.5 * n.z);
  return ambient * open + SUNSHINE * 1.42 * direct * (0.35 + 0.65 * open);
}
`,ti=`${P}${F}${L}${dr}${ei}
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
  float sun = lit(v_world, 0.0024)*transmission(v_world);
  vec3 light = shine(n, ndl * sun, v_open);
  // Light through the leaves when looking towards the sun.
  if (v_part > 1.5) light += vec3(0.62, 0.66, 0.16) * pow(max(dot(-u_sun, eye), 0.0), 3.0) * sun * v_open;
  color = vec4(screen(fogged(made.rgb * light, v_world - u_eye)), coverage);
}`,ni=`${P}${F}${dr}
layout(location = 0) out vec4 o_tint;
layout(location = 1) out vec4 o_face;
void main() {
  float coverage = 1.0;
  vec4 made = surface(vec3(0.0, -1.0, 0.0), coverage);
  if (coverage < 0.5) discard;
  vec3 n = normalize(v_normal);
  o_tint = vec4(pow(made.rgb, vec3(1.0 / 2.2)), 1.0);
  o_face = vec4(0.5 + 0.5 * n.x, 0.5 + 0.5 * n.z, v_open, 1.0);
}`,ri=`${P}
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
  v_world = centre + v_right * ((2.0 * q.x - 1.0) * ${ln[0]} * i_shape.x) + v_up * ((2.0 * q.y - 1.0) * ${ln[1]} * i_stand.w);
  gl_Position = u_vp * vec4(v_world, 1.0);
  // Four portraits of each kind, and the same four in a mirror.
  float side = fract(i_shape.w * 8.0) < 0.5 ? 1.0 : -1.0;
  v_at = (vec2(floor(i_shape.w * 4.0), mod(i_shape.y, 4.0)) + vec2(0.5 + side * (q.x - 0.5), q.y)) / vec2(4.0, 3.0);
  v_right *= side;
  v_back = -look;
  v_look = vec2(0.80 + 0.40 * fract(i_shape.w * 25.71), seen);
}`,ii=`${P}${F}${ei}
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
  float sun = transmission(v_world) * facing(n) * smoothstep(-0.35, 0.45, dot(n, u_sun));
  color = vec4(screen(fogged(linear(tint.rgb / tint.a) * v_look.x * shine(n, sun, face.b), v_world - u_eye)),
    smoothstep(0.1, 0.55, tint.a) * v_look.y);
}`,ai=`${P}${lr}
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
}`,oi=`${P}${F}
in vec3 v_world;
in vec2 v_corner;
flat in float v_part;
void main() {
  // Shafts of light break up solid shadows on dusty ground.
  // The heart of a holm oak lets none through: only its rim is dappled.
  if (v_part > 1.5 && (length(v_corner) > 0.73 || vnoise(v_world.xy * 2.5 + v_world.z) < 0.32)) discard;
}`,si=`${P}${F}${tr}${I}${L}${ar}${or}
uniform mat4 u_vp;
uniform vec3 u_eye;
uniform vec3 u_drone;
uniform vec2 u_origin;
uniform float u_step;
uniform int u_side;
out vec3 v_light;
out vec3 v_soil;
out vec2 v_uv;
void main() {
  vec2 cell = u_origin + (vec2(gl_InstanceID % u_side, gl_InstanceID / u_side) - float(u_side) * 0.5) * u_step;
  vec2 seed = floor(cell / u_step + 0.5);
  vec4 root = tuft(seed, u_step);
  vec2 en = root.xy;
  float a = root.z;
  float z = height(en);
  float dist = length(vec3(en, z) - u_eye);
  float reach = float(u_side) * 0.49 * u_step;
  // Most of them are behind the lens, too far or have not come up: leave those out early.
  gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
  if (dist > reach || (u_vp * vec4(en, z, 1.0)).w < -1.0) return;
  vec3 ground = photo(en);
  float full = grown(seed, u_step, root.w, turf(en, ground.g, track(en)));
  if (full <= 0.0) return;
  int blade = gl_VertexID >> 2;
  vec2 q = vec2(gl_VertexID & 1, (gl_VertexID >> 1) & 1);
  float turn = a * 6.28 + float(blade) * 2.094;
  vec2 side = vec2(cos(turn), sin(turn));
  // The short layer is a fringe: its sheets are wider than their cell and stand around
  // it, so they join up in a carpet instead of showing one by one.
  bool low = u_step < 0.4;
  float kind = low ? 0.0 : 1.0 + floor(hash21(seed + 2.53) * 3.0);
  if (low && fract(a * 7.0 + float(blade) * 0.37) < 0.5) q.x = 1.0 - q.x;
  // From straight above upright sheets are a star, and on edge a stroke. The ground already
  // shows the grass.
  vec3 look = (vec3(en, z) - u_eye) / dist;
  float tall = full * (1.0 - smoothstep(reach * 0.67, reach, dist))
    * (1.0 - (low ? smoothstep(0.32, 0.64, -look.z) : smoothstep(0.62, 0.90, -look.z)))
    * smoothstep(0.06, 0.26, abs(dot(look.xy, vec2(-side.y, side.x))))
    * (kind == 2.0 ? 1.35 : 1.0);
  float wide = low ? min(1.55 * u_step, 4.5 * tall) : (1.5 + 0.7 * a) * tall;
  if(u_site!=0){
    wide*=low?1.18:0.91;
    tall*=low?1.16:(0.51+0.65*hash21(seed+0.31));
  }
  float apart = low ? 0.27 * u_step : 0.10 * tall;
  vec3 p = vec3(en + side * (q.x - 0.5) * wide + vec2(-side.y, side.x) * apart, z + tall * (q.y - 0.05));
  // Match the simulated WSW gusts. Local wind also bends the tallest stems.
  // It has laid them down for months, each in its own way.
  vec2 lean = vec2(0.13, 0.05) + 0.45 * (vec2(hash21(seed + 3.1), hash21(seed + 5.7)) - 0.5);
  float wave = sin(3.13 * u_time - dot(en, vec2(1.12, 0.43)) + a);
  vec2 gust = breeze(en) * (0.067 + 0.041 * wave);
  vec2 delta = en - u_drone.xy;
  float wash = 1.0 - smoothstep(0.07, 0.72, length(vec3(delta, 0.72 * (u_drone.z - z))));
  p.xy += q.y * tall * (lean + gust + wash * delta * 2.6);
  p.z -= q.y * tall * wash * 0.45;
  v_uv = (vec2(q.x, 1.0 - q.y) * 0.98 + vec2(kind + 0.01, 0.01)) * vec2(0.25, 1.0);
  // Upright blades take the sun from the side, and glow against it (Sousa, 2007).
  float through = pow(max(dot(look, u_sun), 0.0), 4.0);
  // They also get back what the sunlit ground around them returns.
  v_light = (SKYLIGHT + vec3(0.13, 0.10, 0.06)) * (1.0 - 0.5 * canopy(en))
    + SUNSHINE * (0.70 + 0.85 * through) * lit(p + vec3(0.0, 0.0, 0.04), 0.0014);
  // The foot of a tuft is in the shade of its own blades.
  v_light *= (0.82 + 0.36 * a) * mix(low ? 0.74 : 0.46, 1.16, q.y);
  v_soil = soil(ground) * vec3(1.13, 1.04, 0.80);
  if(u_site!=0) {
    vec2 uv=(vec2(0.5)+(en-u_grid.xy)/u_grid.z)/vec2(textureSize(u_ortho0,0));
    vec4 rock=textureLod(u_ortho0,uv,0.);
    float exposure=rock.r;
    v_light*=0.29+0.71*exposure*transmission(p);
    float dry = 0.54*vnoise(en*0.47)+0.29*vnoise(en*0.071)+0.17*a;
    v_soil=u_site==1 ? mix(vec3(0.10,0.049,0.013),vec3(0.55,0.335,0.112),dry):
      mix(vec3(0.026,0.087,0.032),vec3(0.31,0.245,0.076),smoothstep(0.28,0.78,dry));
    if(u_site==2) {
      // Share the meadow's damp patches. Within them the tips are warmer
      // than the roots, with occasional stalks whose seed heads have dried.
      float patchiness=0.58*vnoise(en*0.051+rock.b)+0.42*vnoise(en*0.23+rock.b);
      float straw=smoothstep(0.39,0.70,patchiness+0.08*rock.b+0.17*(dry-0.5));
      v_soil=mix(vec3(0.036,0.106,0.031),vec3(0.25,0.204,0.079),straw);
      v_soil*=mix(vec3(0.56,0.72,0.47),vec3(1.12,1.,0.87),q.y);
      if(kind==2.)v_soil+=vec3(0.066,0.041,0.016)*q.y;
    }
    if(u_site==3)v_soil*=vec3(1.28,1.04,0.85);
  }
  gl_Position = u_vp * vec4(p, 1.0);
}`,ci=`${P}${F}
uniform sampler2D u_sprays;
in vec3 v_light;
in vec3 v_soil;
in vec2 v_uv;
out vec4 color;
void main() {
  vec4 blade = texture(u_sprays, v_uv);
  if (blade.a < 0.08) discard;
  // As dry as the pasture around it: the sheet only says how each blade differs from the rest.
  vec3 rgb = v_soil * (0.12 + 0.88 * linear(blade.rgb / blade.a) / vec3(0.42, 0.32, 0.15));
  color = vec4(screen(rgb * v_light), smoothstep(0.08, 0.76, blade.a));
}`,li=`${P}${F}
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_look; // tint and open sky; normal and sun; place on the body and stuff
uniform mat4 u_vp;
out vec3 v_world;
out vec3 v_normal;
out vec3 v_tint;
out vec3 v_cloth;
out vec2 v_open; // to the sky and to the sun, past the rest of the body
flat out vec2 v_feel; // how deep it creases and how much it shines
vec4 digits(float n, float base) {
  vec4 d = floor(n / vec4(1.0, base, base * base, base * base * base));
  return d - base * floor(d / base);
}
const vec2 FEEL[6] = vec2[](vec2(1.0, 0.03), vec2(1.0, 0.09), vec2(0.4, 0.07), vec2(0.0, 0.12), vec2(0.25, 0.09), vec2(0.0, 0.9));
void main() {
  vec4 tint = digits(a_look.x, 64.0) / 63.0;
  vec4 facing = digits(a_look.y, 512.0);
  vec4 cloth = digits(a_look.z, 128.0);
  vec2 e = facing.xy / 255.5 - 1.0;
  vec3 n = vec3(e, 1.0 - abs(e.x) - abs(e.y));
  float under = max(-n.z, 0.0);
  n.xy -= vec2(n.x < 0.0 ? -under : under, n.y < 0.0 ? -under : under);
  v_normal = n;
  v_tint = linear(tint.rgb);
  v_open = vec2(tint.a, facing.z / 63.0);
  v_cloth = cloth.xyz / vec3(127.0, 127.0, 63.5);
  v_feel = FEEL[int(cloth.w)];
  v_world = a_pos;
  gl_Position = u_vp * vec4(a_pos, 1.0);
}`,ui=`${P}${F}${L}
in vec3 v_world;
in vec3 v_normal;
in vec3 v_tint;
in vec3 v_cloth;
in vec2 v_open;
flat in vec2 v_feel;
uniform vec3 u_eye;
out vec4 color;
void main() {
  vec3 n = normalize(v_normal);
  vec3 eye = normalize(u_eye - v_world);
  vec3 dx = dFdx(v_world);
  vec3 dy = dFdy(v_world);
  float footprint = max(length(dx), length(dy));
  // Cloth hangs in long folds and bunches up at the ankles, the knees, and the waist and
  // elbows. The folds fade before they get thinner than a pixel.
  vec3 p = v_cloth;
  vec3 joint = exp(vec3(-200.0, -140.0, -90.0) * pow(p.z - vec3(0.17, 0.52, 1.10), vec3(2.0)));
  vec2 folds = vec2(vnoise(vec2(p.x + 0.7 * p.y, p.z * 0.45 + p.y * 0.3) * 17.0),
    vnoise(vec2((p.y - 0.6 * p.x) * 12.0, p.z * 31.0 + p.x * 17.0)));
  folds = 1.08 - sqrt(pow(2.0 * folds - 1.0, vec2(2.0)) + 0.03);
  float crumpled = v_feel.x * (1.0 - smoothstep(0.007, 0.03, footprint));
  float bunched = 0.25 + joint.x + joint.y + joint.z;
  float crease = crumpled * dot(folds, vec2(0.0065, 0.0045 * bunched));
  vec3 rx = cross(dy, n);
  vec3 ry = cross(n, dx);
  float area = dot(dx, rx);
  n = normalize(abs(area) * n - sign(area) * (dFdx(crease) * rx + dFdy(crease) * ry));
  float sun = max(dot(n, u_sun), 0.0) * v_open.y * lit(v_world + 0.03 * n, 0.002);
  // Half of what is around is sky and the other half, straw in the same light.
  float shade = canopy(v_world.xy);
  vec3 sky = SKYLIGHT * (1.0 - 0.48 * shade);
  vec3 straw = vec3(0.36, 0.28, 0.16) * (sky + 0.72 * SUNSHINE * (1.0 - 0.8 * shade));
  // Less of both gets to the bottom of a fold.
  float open = v_open.x * (1.0 - crumpled * (0.34 - 0.26 * folds.x - 0.26 * min(bunched, 1.0) * (folds.y - 0.3)));
  vec3 light = mix(straw, 1.25 * sky, 0.5 + 0.5 * n.z) * open + SUNSHINE * sun * mix(1.0, open / v_open.x, 0.5);
  float glint = pow(max(dot(reflect(-eye, n), u_sun), 0.0), 18.0) * sun;
  float rim = pow(1.0 - max(dot(n, eye), 0.0), 4.0) * v_open.x;
  vec3 col = v_tint * light + v_feel.y * (SUNSHINE * glint + 0.8 * sky * rim);
  color = vec4(screen(fogged(col, v_world - u_eye)), gl_FragCoord.w/(1.+gl_FragCoord.w));
}`,di=`${P}
uniform sampler2D u_picture;
uniform vec4 u_lens; // tangent of half the view drawn, width over height, bend of the glass, side up
`,ea=`${di}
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
}`,ta=`${di}
uniform vec3 u_shift; // camera travel in the previous optical basis, metres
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
  // Opaque surfaces pack 1/(1+distance) in spare alpha. Sky is at
  // infinity. Grass and foliage keep the underlying terrain's depth.
  vec4 centre=textureLod(u_picture,vec2(p.x,p.y*u_lens.y)*0.5+0.5,0.);
  vec3 middle = centre.rgb;
  float inverseDepth=centre.a/max(1.-centre.a,0.015);
  vec3 c = middle;
  vec3 before = u_was * vec3(p * u_lens.x, 1.0) + u_shift*inverseDepth;
  vec2 run = u_shutter * (before.xy / (max(before.z, 0.1) * u_lens.x) - p);
  run*=min(1.,0.034/max(length(run),0.00001));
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
}`,na={rain:[`${P}${F}
uniform mat4 u_vp;
uniform vec3 u_velocity;
uniform vec3 u_air;
uniform float u_pixel;
uniform bool u_wind;
out vec2 v_drop;
flat out float v_strength;
void main(){
  float i=float(gl_InstanceID);
  vec2 seed=vec2(mod(i,131.),floor(i/131.));
  vec3 jitter=vec3(hash21(seed),hash21(seed+3.1),hash21(seed+9.7));
  float fall=5.4+3.9*hash21(seed-5.4);
  vec3 speed=vec3(u_wind?vec2(2.82,1.03):vec2(0.),-fall);
  vec3 delta=mod(16.*jitter+speed*u_time-u_viewOrigin+8.,16.)-8.;
  float d=length(delta);
  // Use the measured flow for exposure. A fixed mean drift transports
  // the volume between frames so a local gust cannot teleport the drops.
  vec3 run=u_air-vec3(0.,0.,fall)-u_velocity;
  vec3 across=cross(delta,run);
  across/=max(length(across),0.0001);
  float near=smoothstep(0.10,0.65,d);
  float width=max(0.0014,d*u_pixel*0.88);
  v_drop=vec2(float(gl_VertexID & 1),float(gl_VertexID >> 1))*2.-1.;
  vec3 p=u_viewOrigin+delta+run*v_drop.y*0.009+across*v_drop.x*width;
  v_strength=near*(1.-smoothstep(4.,7.9,d))*min(0.51,0.0017/width)*(0.47+0.52*jitter.z);
  gl_Position=u_vp*vec4(p,1.);
}`,`${P}
in vec2 v_drop;
flat in float v_strength;
out vec4 color;
void main(){
  float profile=(1.-v_drop.x*v_drop.x)*(1.-v_drop.y*v_drop.y);
  color=vec4(0.84,0.93,1.,v_strength*profile);
}`],sky:[rr,ir],terrain:[sr,cr],tree:[ur,ti],portrait:[ur,ni],far:[ri,ii],shadow:[ai,oi],grass:[si,ci],walker:[li,ui],lens:[ea,ta]},ra=`${P}
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in float a_material;
layout(location = 3) in vec4 a_surface;
layout(location = 4) in vec2 a_light;
uniform mat4 u_vp;
uniform bool u_mirror;
out vec3 v_world;
out vec3 v_normal;
flat out int v_mat;
out vec4 v_surface;
out vec2 v_light;
void main() {
  v_world = a_pos;
  v_normal = a_normal;
  v_mat = int(a_material);
  v_surface = a_surface;
  v_light = a_light;
  gl_Position = u_vp * vec4(a_pos.xy, u_mirror ? -a_pos.z : a_pos.z, 1.0);
  if(u_mirror && v_mat==0)gl_Position=vec4(2.,2.,2.,1.);
}`,ia=`
uniform vec4 u_windows[2]; // YZ bounds of the glass
float band(float x, float from, float to, float soft) {
  return smoothstep(from - soft, from + soft, x) - smoothstep(to - soft, to + soft, x);
}
// Share of the sun that gets past the frames. The texels of a shadow map would show along lines
// that long. The sun is half a degree wide, so the farther from the glass, the softer they are.
float sunbeam(vec3 p, float footprint) {
  float far = (p.x + 6.0) / -u_sun.x;
  vec2 q = p.yz + u_sun.yz * far;
  float soft = 0.0047 * far + footprint;
  vec4 glass = q.x < 4.0 ? u_windows[0] : u_windows[1];
  float mullion = mod(q.x - glass.x + 0.725, 1.45) - 0.725;
  return band(q.x, glass.x, glass.z, soft) * (1.0 - band(mullion, -0.061, 0.035, soft))
    * band(q.y, 1.11, glass.w, soft) * (1.0 - band(q.y, 2.49, 2.602, soft));
}`,aa=`${P}
in vec3 v_world;
flat in int v_mat;
void main() {
  if (v_mat == 8 || v_world.x < -5.87) discard;
}`,oa=`${P}${F}${ia}${nr}
in vec3 v_world;
in vec3 v_normal;
flat in int v_mat;
in vec4 v_surface;
in vec2 v_light;
uniform sampler2D u_ambient; // workshopLight: contact, sky, sunlit floor and lamps
uniform highp sampler2DShadow u_daylight;
uniform sampler2D u_detail;
uniform sampler2D u_dome;
uniform float u_turn; // of the sky, so that its sun is the one that comes in
uniform mat4 u_light;
uniform vec3 u_eye;
uniform vec3 u_drone;
out vec4 color;
const vec3 PAINT = vec3(0.92, 0.92, 0.87);
const vec3 TEAL = vec3(0.15, 0.36, 0.385);
const vec3 ORANGE = vec3(0.945, 0.405, 0.098);
const vec3 LIME = vec3(0.874, 0.848, 0.76);
// The sky seen from inside: far brighter than anything the windows light.
const vec3 OUTSIDE = vec3(2.5, 3.0, 3.6);

// A tent over 5x5 texels in nine bilinear reads: with fewer, the edges of the shadows wave.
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

// Share of a rectangle that is left once a reflection blurs it over some metres.
float seen(vec2 p, vec4 bounds, float soft) {
  return band(p.x, bounds.x, bounds.z, soft) * band(p.y, bounds.y, bounds.w, soft);
}

// What a ray finds in the room: its shell, the windows and the lamps. The rougher
// the surface that reflects them and the farther they are, the softer their edges.
vec3 surroundings(vec3 p, vec3 ray, float spread) {
  bool south = p.y < 4.0;
  vec3 pace = 1.0 / max(abs(ray), 1e-4);
  vec3 shell = vec3(ray.x < 0.0 ? p.x + 6.0 : 6.0 - p.x, ray.y < 0.0 ? p.y - (south ? -4.0 : 4.1) : (south ? 3.9 : 12.0) - p.y,
    ray.z < 0.0 ? p.z : 4.0 - p.z);
  vec3 reach = max(shell, 0.0) * pace;
  float t = min(reach.x, min(reach.y, reach.z));
  float soft = 0.02 + spread * t;
  float rise = p.z + ray.z * t;
  vec3 found = mix(linear(TEAL) * 0.5, linear(LIME) * 0.6, smoothstep(0.87 - soft, 0.87 + soft, rise));
  found = mix(vec3(0.20, 0.19, 0.175), found, smoothstep(-soft, soft, rise));
  found = mix(found, vec3(0.30, 0.295, 0.28), smoothstep(4.0 - 2.0 * soft, 4.0 + soft, rise));
  if (ray.z > 0.01) {
    float far = (3.67 - p.z) / ray.z;
    vec2 hit = p.xy + ray.xy * far;
    float blur = 0.02 + spread * far;
    vec2 off = vec2(abs(hit.x) - 2.325, abs(abs(hit.y - (south ? 0.4 : 7.6)) - 2.0));
    if (far > 0.0) found += vec3(6.5, 5.7, 4.3) * seen(off, vec4(-0.775, -0.07, 0.775, 0.07), blur);
  }
  float open = 0.0;
  if (ray.x < -0.01) {
    float far = (p.x + 5.95) / -ray.x;
    open = seen(p.yz + ray.yz * far, south ? u_windows[0] : u_windows[1], 0.02 + spread * far);
  }
  if (ray.y > 0.01) {
    float far = (11.94 - p.y) / ray.y;
    float door = (4.0 - p.y) / ray.y;
    float north = seen(p.xz + ray.xz * far, vec4(-5.0, 1.48, 1.5, 3.26), 0.02 + spread * far);
    if (south) north *= seen(p.xz + ray.xz * door, vec4(-1.24, -9.0, 1.24, 2.76), 0.02 + spread * door);
    open += north;
  }
  return mix(found, OUTSIDE, min(open, 1.0));
}

// How much of its surroundings a painted, sealed or bare surface reflects: the
// fit of the environment BRDF by Karis (2014) for a dielectric of four per cent.
float sheen(float rough, float facing) {
  vec4 r = rough * vec4(-1.0, -0.0275, -0.572, 0.022) + vec4(1.0, 0.0425, 1.04, -0.04);
  float a = min(r.x * r.x, exp2(-9.28 * facing)) * r.x + r.y;
  return max(0.0, 0.04 * (r.z - 1.04 * a) + 1.04 * a + r.w);
}


uniform int u_room;
uniform bool u_mirror;
uniform sampler2D u_return;
uniform vec2 u_size;

float pattern(float x, float pitch) {return abs(fract(x/pitch+0.5)-0.5)*pitch;}
vec3 timber(vec2 q,float grit){
  float warp=(vnoise(q*vec2(1.7,0.68))-0.5)*0.051;
  vec2 knot=fract(q*vec2(1.7,0.43)+0.13)-0.5;
  float ring=q.x+warp+0.037*exp(-dot(knot,knot)*48.);
  float flute=vnoise(vec2(84.*ring,q.y*1.76));
  float heart=vnoise(vec2(25.*ring,q.y*0.49));
  return mix(vec3(0.47,0.31,0.196),vec3(0.744,0.559,0.365),0.60*heart+0.29*flute+grit);
}
// Hand-composed prints, with the pigments broken up by the weave of the canvas.
vec3 pigment(vec2 q,float seed,float grit,float footprint){
  vec3 paper=vec3(0.91,0.835,0.688);
  vec3 ink=vec3(0.091,0.105,0.114);
  vec3 rust=vec3(0.822,0.278,0.11);
  vec3 teal=vec3(0.078,0.335,0.35);
  float id=floor(seed*4.);
  vec3 paint=paper;
  if(id<1.){
    q.x+=0.012*sin(q.y*13.);
    float d=length((q-vec2(0.47,0.618))*vec2(1.,1.12));
    if(d<0.289)paint=rust;
    for(int i=0;i<5;i++){
      float k=float(i);
      if(q.y<0.172+0.072*k+0.23*vnoise(vec2(3.2*q.x,5.1*k))-0.126*q.x)
        paint=mix(teal,ink,k*0.2);
    }
    if(q.y<0.14+0.33*q.x+0.047*sin(12.*q.x))paint=ink;
  }else if(id<2.){
    vec2 h=(q-vec2(0.5,0.47))*vec2(0.96,1.35);
    float d=length(vec2(h.x,max(h.y,0.)));
    if(d<0.412 && q.y>0.071)paint=mix(ink,teal,step(0.23,d));
    if(d<0.392 && q.y>0.13)paint=mix(paint,paper,lines(pattern(d,0.035),0.005,footprint)*min(1.,0.008/footprint));
    if(length(h-vec2(-0.175,-0.19))<0.188)paint=rust;
  }else{
    vec2 h=q-0.5;
    float fold=abs(0.56*h.x+0.85*h.y);
    if(length(h-vec2(-0.11,0.096))<0.3)paint=id<3.?rust:teal;
    if(q.x>0.48 && q.y<0.52)paint=vec3(0.914,0.598,0.172);
    if(fold<0.102 || (q.x>0.63 && q.y>0.42 && q.x<0.72))paint=ink;
    if(fold<0.034 && q.x<0.34)paint=paper;
  }
  return paint*(0.94+grit+0.075*vnoise(q*51.));
}
float slab(vec2 q,vec2 size,float width,float aa){
  vec2 seam=abs(fract(q/size+0.5)-0.5)*size;
  return lines(min(seam.x,seam.y),width,aa)*min(1.,2.*width/aa);
}
vec3 interior(vec3 p,vec3 n,vec3 eye,vec2 uv,vec2 bounds,vec2 plan,vec2 edge,
              float aa,float grain,float dirt,float rough,vec3 side,vec3 rise,vec2 lean){
  int mat=v_mat;
  if(mat==30){mat=20;lean=vec2(0.);}
  bool garage=u_room==3;
  bool flatFloor=mat==0;
  bool loft=u_room==1;
  vec3 rgb=vec3(0.87,0.833,0.756);
  vec2 st=uv/bounds;
  float polish=0.66;
  float rim=min(edge.x,edge.y);
  float oxide=0.46*grain+0.09*(dirt-0.5);
  float cloud=vnoise(plan*2.35+0.4*rough);
  vec3 lamp=garage?vec3(0.70,0.90,1.0):vec3(1.,0.74,0.45);
  if(mat==7) return lamp*(1.9+0.95*smoothstep(0.,0.023,rim));
  if(mat==8) {
    // Skyline behind the glazing, projected onto successive distant planes.
    vec3 outRay=-eye;
    float horizon=outRay.z+0.062;
    vec3 day=mix(vec3(0.95,0.71,0.46),vec3(0.61,0.77,0.95),smoothstep(-0.1,0.28,horizon));
    for(int j=0;j<3;j++){
      float k=float(j);
      float depth=(124.-k*43.+dot(p,n))/max(dot(n,eye),0.012);
      vec3 world=p+outRay*depth;
      float along=dot(world,side);
      float block=floor(along/10.);
      float variation=hash21(vec2(block,k*4.819));
      float roof=variation*20.-6.-k*4.;
      float bay=fract(along*0.1);
      if(bay>0.38 && bay<0.7 && variation>0.3)roof+=1.35;
      if(world.z<roof){
        vec2 cell=vec2(along*0.69,world.z*0.35);
        float grid=step(0.38,fract(cell.y))*step(0.32,fract(cell.x))*step(1.4,roof-world.z);
        vec3 facade=mix(vec3(0.75,0.7,0.58),vec3(0.36,0.46,0.51),variation);
        vec3 pane=mix(vec3(0.15,0.21,0.25),vec3(0.95,0.81,0.62),hash21(floor(cell)));
        day=mix(vec3(0.68,0.72,0.76),mix(facade,pane,grid)*(0.52+0.36*bay),0.34+0.23*k);
      }
    }
    return day*1.05*(1.+grain-0.23*exp(-16.*rim))+vec3(0.57,0.41,0.28)*pow(max(0.,dot(outRay,u_sun)),11.);
  }
  if(mat==25 || mat==29){
    if(mat==25){
      vec2 s=(st-0.5)*vec2(3.7,1.);
      float arrow=max(rectangle(s,vec2(0.78,0.089),aa),lines(abs(s.y)+s.x-0.8,0.10,aa)*step(0.37,s.x));
      return mix(vec3(0.013,0.76,0.35),vec3(1.9),arrow);
    }
    return vec3(2.7,0.075,0.017)*(bounds.y>0.09 ? mix(0.12,1.,step(0.51,fract((plan.x-plan.y)/0.42))) : 1.);
  }
  if(flatFloor){
    if(loft){
      float row=floor(p.x/0.18);
      vec2 q=vec2(p.x,p.y+1.6*hash21(vec2(row,3.8)));
      vec2 board=floor(q/vec2(0.18,1.84));
      float seam=slab(q,vec2(0.18,1.84),0.0016,aa);
      rgb=timber(q,grain*0.66)*(0.81+0.31*hash21(board))*(1.-0.66*seam);
      polish=0.36+0.12*cloud+0.165*seam;
      lean+=vec2(0.013,0.002)*(rough-0.5);
    }else if(garage){
      vec2 s=vec2(abs(p.x),p.y);
      float joint=slab(p.xy,vec2(3.,4.),0.006,aa);
      float grit=0.16*dirt+0.17*cloud+0.16*rough+0.62*grain;
      float tread=lines(abs(s.x-0.91)-0.038,0.036,aa+0.17);
      rgb=vec3(0.30,0.317,0.326)*(0.63+grit-0.47*joint-0.17*tread);
      float parking=lines(pattern(p.y-2.27,2.4),0.044,aa)*step(2.14,s.x);
      float stripe=lines(s.x-1.72,0.051,aa);
      float arrows=lines(fract((p.y+0.73)/4.8)*4.8+s.x-2.39,0.10,aa)*step(s.x,0.55);
      float lane=max(stripe,arrows);
      float marked=max(lane,parking)*smoothstep(0.13,0.31,grit+0.05);
      rgb=mix(rgb,mix(vec3(0.89),vec3(1.,0.643,0.063),lane),marked);
      float wet=smoothstep(0.39,0.74,cloud*0.56+dirt*0.44+grain);
      polish=mix(0.42,0.12,wet)+marked*0.14;
      rgb*=1.-0.29*wet;
      lean=vec2(grain,(rough-0.5)*0.17)*(0.19-0.115*wet);
    }else{
      float mortar=slab(p.xy,vec2(1.42,1.82),0.003,aa);
      float chip=vnoise(plan*207.);
      rgb=vec3(0.776,0.726,0.657)*(0.92+0.092*cloud+0.092*grain-0.47*mortar-0.16*smoothstep(0.72,0.91,chip));
      polish=0.27+0.14*rough;
      lean*=0.27;
    }
    float mark=max(lines(abs(p.x)-0.136,0.033,aa)*step(abs(p.y),0.23),lines(p.y,0.032,aa)*step(abs(p.x),0.136));
    float d=length(p.xy);
    if(d<0.54){
      rgb=mix(vec3(0.104,0.116,0.124),vec3(0.947,0.933,0.89),max(mark,lines(d-0.48,0.016,aa)));
      polish=0.63;
    }
  }else if(mat==12 || mat==20 || mat==28){
    float stone=vnoise(plan*0.68+0.23*cloud);
    rgb=vec3(0.92,0.882,0.802)*(0.94+0.061*cloud+0.045*stone+0.22*grain);
    if(mat!=12){
      float wave=plan.x*0.76-0.34*plan.y+0.87*stone+0.17*cloud+0.035*rough;
      float vein=lines(pattern(wave,0.92),0.005,0.018+aa);
      if(mat==28)rgb*=0.94-0.31*vein+0.14*stone;
      else rgb*=0.97-0.09*vein-0.21*slab(plan,vec2(1.4,0.7),0.002,aa)+0.051*rough;
      polish=mat==28?0.25:0.54;
    }
    if(p.z<0.093 && n.z==0.)rgb*=0.45;
  }else if(mat==13){
    vec2 q=bounds.x>bounds.y?plan.yx:plan;
    rgb=timber(q+0.84,grain);
    if(bounds.y>0.42 && bounds.x>1.3 && n.z==0.)rgb*=1.-0.63*lines(pattern(plan.x,0.57),0.003,aa);
    polish=0.41;
  }else if(mat==14 || mat==18){
    rgb=mat==14?vec3(0.15,0.143,0.137):vec3(0.818,0.535,0.22);
    rgb*=0.98+oxide+0.11*rough;
    polish=mat==14?0.34:0.21;
  }else if(mat==15 || mat==16 || mat==26){
    vec2 weave=sin(plan*1477.);
    rgb=mat==15?vec3(0.87,0.786,0.662):vec3(0.791,0.288,0.123);
    if(mat==26){
      rgb=mix(vec3(0.72,0.545,0.371),vec3(0.306,0.188,0.132),lines(pattern(uv.x+uv.y,0.35),0.036,aa));
      if(rim<0.154)rgb*=0.57;
    }
    rgb*=0.97+grain+0.062*weave.x*weave.y*(1.-smoothstep(0.001,0.004,aa));
    rgb*=1.-0.19*lines(rim-0.022,0.002,aa);
    if(mat!=26)lean=0.024*vec2(grain,weave.x*weave.y);
    polish=0.87;
  }else if(mat==17){
    float book=floor(plan.x*29.);
    rgb=mix(vec3(0.156,0.207,0.207),vec3(0.873,0.416,0.137),hash21(vec2(book,floor(p.z*1.65))));
    rgb=mix(rgb,vec3(0.84,0.76,0.594),step(0.7,hash21(vec2(book,17.1))));
    rgb*=1.-0.7*lines(pattern(plan.x,1./29.),0.001,aa);
    if(st.y>0.83 || st.y<0.09)rgb*=1.24;
  }else if(mat==19){
    if(loft) {
      // A three-colour linocut with paper fibres and overlapping ridgelines.
      vec2 q=st;
      if(p.y>8.)q.x=1.-q.x;
      rgb=mix(vec3(0.94,0.83,0.68),vec3(0.84,0.326,0.115),
        1.-smoothstep(0.179,0.181,length(q-vec2(0.64,0.66))));
      for(int j=0;j<4;j++) {
        float i=float(j);
        float h=0.56-0.123*i+0.085*sin(6.7*q.x+1.93*i)+0.059*vnoise(vec2(q.x*8.,i*9.));
        vec3 pigment=mix(vec3(0.47,0.589,0.51),vec3(0.056,0.151,0.189),i/3.);
        rgb=mix(rgb,pigment,1.-smoothstep(h-0.001,h+0.001,q.y));
      }
      rgb*=1.+grain*0.52;
    }else{
      float design=hash21(floor(p.xy+0.5-side.xy*uv.x));
      if(abs(n.y)>0.99 && p.y>8.)design=p.x<0.?0.1:0.89;
      rgb=pigment(st,design,grain,aa/min(bounds.x,bounds.y));
    }
    rgb=mix(vec3(0.945,0.927,0.861),rgb,smoothstep(0.048,0.048+aa,rim));
  }else if(mat==21 || mat==22){
    float formed=slab(plan,vec2(2.,0.84),0.004,aa);
    rgb=vec3(0.5,0.51,0.53)*(0.79+0.16*dirt+0.26*cloud+grain-0.38*formed);
    if(p.z>0.51 && p.z<1.83 && n.z==0.) rgb=mix(rgb,vec3(1.,0.59,0.09)*(0.96+grain),mat==22?1.:0.61);
    if(mat==22){
      if(p.z<0.26)rgb=mix(vec3(0.07),vec3(1.,0.64,0.084),step(0.5,fract((uv.x+p.z)/0.19)));
      vec2 q=(uv-vec2(bounds.x*0.5,1.29))*vec2(1.3,1.);
      if(n.x< -0.5 || n.y>0.5)q.x=-q.x;
      float id=lines(length(max(vec2(0.),abs(q+vec2(0.127,0.))-vec2(0.032,0.097)))-0.062,0.022,aa);
      if(p.y<5.)id=max(id,rectangle(q-vec2(0.126,0.),vec2(0.026,0.184),aa));
      else {
        float seven=max(rectangle(q-vec2(0.127,0.159),vec2(0.104,0.023),aa),lines(q.x-0.136-0.4*q.y,0.023,aa)*step(abs(q.y),0.16));
        id=max(id,seven);
      }
      rgb=mix(rgb,vec3(0.109,0.105,0.092),id);
    }
    polish=0.79;
  }else if(mat==23){
    rgb=vec3(0.75,0.102,0.059)*(0.98+oxide);
    lean*=0.07;
    polish=0.29;
  }else if(mat==24){
    float shutter=pattern(p.z,0.113);
    rgb=vec3(0.218,0.25,0.283)*(0.81+0.22*cloud-0.46*lines(shutter,0.005,aa));
    lean.y+=0.34*sin(p.z*55.6);
    polish=0.37;
  }else if(mat==31){
    rgb=vec3(0.66,0.325,0.185)*(0.86+0.13*rough+grain);
    if(n.z>0.5 && rim>0.018)rgb=vec3(0.17,0.11,0.08)*(0.83+0.24*dirt);
  }else if(mat==32){
    float rib=abs(st.x-0.5);
    float veins=sin(92.*st.y-19.*rib);
    rgb=mix(vec3(0.092,0.213,0.082),vec3(0.49,0.64,0.235),clamp(st.y*0.49+cloud*0.24+n.z*0.23,0.,1.));
    rgb*=0.83+0.11*veins+0.37*lines(rib,0.014,aa)+0.54*st.y;
    lean=vec2(0.);
    polish=0.36;
  }else if(mat==27){
    rgb=vec3(0.262,0.344,0.302)*(1.+oxide);
    if(bounds.x>1.4 && n.z==0.)rgb*=1.-0.83*lines(pattern(plan.x,0.54),0.004,aa);
    polish=0.49;
  }
  vec4 baked=texture(u_ambient,v_light/vec2(textureSize(u_ambient,0)));
  vec3 bounce=baked.gba*baked.gba;
  vec3 m=normalize(n+side*lean.x+rise*lean.y);
  float direct=garage?0.:daylight(p)*sunbeam(p,0.5*aa)*max(0.,dot(m,u_sun));
  vec3 ambient=garage?vec3(0.118,0.16,0.209):vec3(0.245,0.214,0.179);
  ambient*=0.94+0.21*m.z;
  ambient+=bounce.x*vec3(2.47,2.97,3.35)+bounce.y*vec3(1.43,0.973,0.61);
  ambient+=bounce.z*lamp*(garage?2.16:1.75);
  if(garage){
    ambient+=vec3(3.9,0.064,0.009)*exp(-length(vec3(0.62*p.x,p.y-11.68,p.z-2.8))*1.07);
    ambient+=vec3(0.055,0.81,0.52)*exp(-length(vec3(p.x,p.y+3.89,p.z-2.72))*1.27);
  }
  vec3 L=ambient*(0.085+0.915*baked.r)+vec3(3.81,2.65,1.52)*direct;
  float facing=max(0.,dot(m,eye));
  vec3 spec=reflect(-eye,m);
  vec3 radiance=L*linear(rgb);
  if(flatFloor && !u_mirror) {
    vec2 tc=gl_FragCoord.xy/u_size;
    vec2 wobble=lean.xy*0.034;
    vec3 reflected=scene(textureLod(u_return,tc+wobble,clamp(polish*9.3-0.7,0.,5.8)).rgb);
    float fresnel=0.052+0.49*pow(1.-facing,4.);
    float finish=garage?1.13:loft?0.58:0.86;
    radiance=mix(radiance,reflected,clamp(finish*fresnel*(1.6-1.74*polish),0.,0.78));
  }else if(!garage && polish<0.6){
    radiance+=sheen(polish,facing)*surroundings(p,spec,0.84*polish*polish)*baked.r*(mat==18?vec3(2.4,1.38,0.52):vec3(0.47));
  }
  radiance+=vec3(1.,0.89,0.56)*direct*0.48*pow(max(0.,dot(spec,u_sun)),64.);
  radiance*=aircraftShadow(p,n,direct);
  float h=u_drone.z-p.z;
  if(h>0. && n.z>0.5)radiance*=1.-0.57*exp(-h*1.36)*(1.-smoothstep(0.04,0.108+0.23*h,length(p.xy-u_drone.xy)));
  float dust=1.-exp(-distance(p,u_eye)*(garage?0.009:0.004));
  return mix(radiance,garage?vec3(0.08,0.125,0.19):vec3(0.65,0.51,0.37),dust);
}

void main() {
  vec3 p = v_world;
  float depth=gl_FragCoord.w/(1.+gl_FragCoord.w);
  vec3 n = normalize(v_normal);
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
  // Up close every material has a grain of its own: sand, brush marks that run
  // down a wall or the fibres along a board.
  bool lengthwise = size.x > size.y;
  vec2 fibre = v_mat == 3 ? (lengthwise ? plan * vec2(0.21, 3.7) : plan * vec2(3.7, 0.21))
    : v_mat == 1 ? plan * vec2(1.31, 0.23) : plan * 2.3;
  vec4 fine = texture(u_detail, fibre) - 0.5;
  float near = 1.0 - smoothstep(0.0012, 0.006, aa);
  float grain = (grit.x + 0.46 * grit.y) * 0.13 + 0.10 * near * fine.r;
  // The two axes of the face, and how much its surface leans along them.
  vec3 side = abs(n.x) > 0.5 ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0);
  vec3 rise = abs(n.z) > 0.5 ? vec3(0.0, 1.0, 0.0) : vec3(0.0, 0.0, 1.0);
  vec2 lean = near * 0.10 * fine.ra;
  // Edges are rounded by a few millimetres: a glint when close, nothing from afar.
  float corner = v_mat < 3 ? 0.0 : v_mat == 6 ? 0.002 : 0.004;
  lean += sign(uv - 0.5 * size) * (1.0 - smoothstep(vec2(0.0), vec2(corner + aa), edge)) * min(1.0, corner / aa) * 0.9;
  if (u_room>0) {
    color=vec4(screen(interior(p,n,eye,uv,size,plan,edge,aa,grain,dirt,rough,side,rise,lean)),depth);
    return;
  }
  vec3 base = PAINT;
  float polish = 0.5; // roughness

  if (v_mat == 0) {
    // Power-floated concrete: burnished clouds, fine aggregate where it is worn,
    // oil by the benches and dust along the walls.
    vec2 joint = abs(fract((p.xy + vec2(1.12, 0.75)) / 2.4 + 0.5) - 0.5) * 2.4;
    float saw = min(joint.x, joint.y);
    float seam = lines(saw, 0.0016, aa) * min(1.0, 0.0032 / aa);
    vec2 swath = p.xy + (dirt - 0.5) * 0.012;
    float arc = abs(length(swath - vec2(-0.9, 2.2)) - 2.9);
    float skid = lines(arc - 0.16, 0.03, 0.02 + aa) + lines(arc - 0.02, 0.017, 0.02 + aa);
    float cloud = vnoise(p.xy * vec2(0.6, 0.8) + rough * 0.14);
    float oil = smoothstep(0.66, 0.86, vnoise(p.xy * 0.83 + 7.3) + 0.12 * grit.x) * smoothstep(1.6, 4.0, abs(p.x));
    float stones = near * (smoothstep(0.24, 0.42, fine.a) - 0.8 * smoothstep(0.30, 0.46, fine.b + 0.3 * fine.a));
    float dust = exp(-3.5 * min(edge.x, edge.y));
    base = vec3(0.565, 0.555, 0.525) * (0.82 + 0.20 * cloud + 0.10 * rough + 0.085 * dirt + 1.15 * grain
      + 0.10 * stones - 0.55 * seam - 0.05 * lines(saw, 0.004, 0.012 + aa) - 0.13 * skid * dirt - 0.20 * oil);
    base = mix(base, vec3(0.60, 0.565, 0.50), 0.30 * dust);
    polish = 0.46 - 0.16 * cloud + 0.12 * rough + 0.22 * dust - 0.10 * oil + 0.10 * grit.x;
    // Floor paint chips at the scale of the sand under it, more where feet pass.
    vec2 e = abs(p.xy - vec2(0.0, 7.0));
    vec2 zone = e - vec2(1.84, 0.94);
    float safety = lines(max(zone.x, zone.y), 0.027, aa) * step(0.74, max(e.x * 0.55, e.y));
    float path = lines(abs(p.x) - 1.03, 0.026, aa) * step(-0.47, p.y) * step(p.y, 5.55);
    float wear = rough + 0.55 * dirt + 0.55 * grit.x + 0.5 * near * fine.r;
    float kept = 0.30 + 0.70 * smoothstep(0.42, 0.62, wear);
    float radius = length(p.xy);
    float h = max(lines(abs(p.x) - 0.19, 0.04, aa) * step(abs(p.y), 0.32),
                  lines(p.y, 0.04, aa) * step(abs(p.x), 0.19));
    float disc = 1.0 - smoothstep(0.71, 0.71 + aa, radius);
    float mark = max(h, lines(radius - 0.7, 0.0325, aa));
    base = mix(base, vec3(0.94, 0.66, 0.21) * (0.93 + grain), max(safety, path) * kept);
    base = mix(base, TEAL * (0.92 + 0.12 * dirt + grain), disc * (0.62 + 0.38 * smoothstep(0.12, 0.34, wear)));
    base = mix(base, PAINT * (0.93 + 0.07 * dirt + grain), mark * (0.55 + 0.45 * smoothstep(0.14, 0.36, wear)));
    polish = mix(polish, 0.40 + 0.10 * rough, max(disc, max(safety, path)));
    lean += (joint.x < joint.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0)) * 0.3 * seam;
  } else if (v_mat == 1) {
    // Limewashed blockwork with raked joints, painted skirting and a line at bench height.
    float row = floor(p.z * 4.0);
    vec2 block = fract(plan * vec2(1.75, 4.) + vec2(0.5 * mod(row, 2.0), 0.0));
    vec2 gap = min(block, 1.0 - block) / vec2(1.75, 4.0);
    float mortar = lines(min(gap.x, gap.y), 0.0025, 0.004 + aa) * min(1.0, 0.007 / aa);
    lean += sign(block - 0.5) * (1.0 - smoothstep(vec2(0.002), vec2(0.011) + aa, gap)) * min(1.0, 0.011 / aa) * 0.5;
    float tone = hash21(vec2(floor(plan.x * 1.75 + 0.5 * mod(row, 2.0)), row)) - 0.5;
    float painted = smoothstep(0.87 + aa, 0.87, p.z);
    base = mix(LIME, TEAL, painted);
    base = mix(base, ORANGE, lines(p.z - 0.98, 0.017, aa));
    if (p.z < 0.112) base = vec3(0.14, 0.174, 0.18);
    // Water and dust have run down it for years.
    float streaks = grit.x * 0.5 + fine.a * 0.55 + fine.r * 0.35;
    base *= 0.93 + 0.075 * dirt + 0.06 * rough + 0.045 * tone - 0.10 * mortar + 0.45 * grain
      + 0.055 * streaks - 0.13 * exp(-7.0 * p.z) - 0.05 * exp(-3.0 * max(0.0, 4.0 - p.z));
    polish = mix(0.88, 0.56 + 0.14 * rough, max(painted, lines(p.z - 0.98, 0.017, aa)));
  } else if (v_mat == 2) {
    float panel = p.x * 1.61 + 0.5;
    float seam = abs(fract(panel) - 0.5);
    base = vec3(0.73, 0.73, 0.69) * (0.96 + 0.05 * hash21(vec2(floor(panel + 0.5), 3.0)) + 0.03 * rough
      + 0.35 * grain - 0.30 * lines(seam, 0.006, aa * 1.6));
    polish = 0.9;
  } else if (v_mat == 3) {
    // A sawn end shows its plies; the face, fibres and a few darker growth rings.
    bool sawn = n.z == 0.0;
    float crossGrain = lengthwise ? uv.y : uv.x;
    float veins = smoothstep(0.30, 0.72, vnoise(vec2(crossGrain * 13.0 + 0.7 * dirt, (lengthwise ? uv.x : uv.y) * 0.6)));
    float plies = sawn && size.y < 0.2 ? step(0.5, fract(uv.y / 0.017)) * (1.0 - smoothstep(0.004, 0.012, aa)) : 0.0;
    base = vec3(0.77, 0.548, 0.31) * (0.89 + 0.14 * dirt + 0.6 * grain + 0.14 * fine.r + 0.10 * fine.a
      - (sawn ? 0.24 * plies : 0.13 * veins));
    polish = 0.52 + 0.2 * fine.a;
  } else if (v_mat == 4 || v_mat == 5) {
    base = v_mat == 4 ? vec3(0.20, 0.249, 0.261) : ORANGE;
    // Black warning bands stay on the front and back faces of the jambs.
    if (v_mat == 5 && size.y > 2.6 && size.x < 0.2 && n.y != 0.0) {
      float stripe = smoothstep(0.43, 0.50, fract((p.z + p.x) * 4.4));
      if (p.z < 0.42 || p.z > 2.31) base = mix(base, vec3(0.157, 0.147, 0.133), stripe);
    }
    base *= 0.95 + 0.07 * dirt + 0.05 * rough + grain * 0.6;
    polish = 0.44 + 0.14 * dirt;
  } else if (v_mat == 6) {
    // Kraft paper over fluted board, with a tape seam, a way-up mark and a shipping sticker.
    float flutes = sin(uv.x * 900.0) * (1.0 - smoothstep(0.0008, 0.0022, aa));
    base = vec3(0.724, 0.531, 0.31) * (0.95 + 0.1 * dirt + grain + 0.012 * flutes);
    float tape = lines(st.x - 0.5, 0.06, aa) * (n.z != 0.0 ? 1.0 : step(0.82, st.y));
    base = mix(base, vec3(0.855, 0.685, 0.436), tape);
    polish = mix(0.86, 0.3, tape);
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
    float cap = 1.0 - smoothstep(0.0, 0.03 + aa, edge.x);
    color = vec4(screen(vec3(2.35, 1.98, 1.29) * (1.0 - 0.6 * cap)), depth);
    return;
  } else if (v_mat == 8) {
    // The photographed sky over a line of trees. Exposed for the room, it is all but white.
    vec3 ray = -eye;
    float heading = atan(ray.x, ray.y);
    float trees = -0.02 + 0.035 * vnoise(vec2(heading * 9.0, 3.0)) + 0.035 * vnoise(vec2(heading * 31.0, 8.0)) + 0.012 * vnoise(vec2(heading * 140.0, 5.0));
    vec3 sky = scene(textureLod(u_dome, vec2((heading + u_turn) / 6.2831853, 1.0 - asin(clamp(ray.z, 0.0, 1.0)) / 1.5707963), 0.0).rgb);
    float glare = pow(max(0.0, dot(ray, u_sun)), 5.0);
    vec3 yard = mix(vec3(0.42, 0.48, 0.40), vec3(1.05, 0.96, 0.74), smoothstep(-0.03, -0.09, ray.z));
    vec3 glass = mix(yard, sky * 1.8, smoothstep(trees - 0.018, trees + 0.018, ray.z));
    glass += vec3(0.9, 0.76, 0.54) * glare;
    // Dust in the corners of the pane, and the room in it when seen at a slant.
    glass *= 1.0 - 0.10 * exp(-24.0 * min(edge.x, edge.y)) - 0.05 * dirt;
    glass += sheen(0.08, max(0.0, dot(n, eye))) * surroundings(p, reflect(ray, n), 0.01);
    color = vec4(screen(glass), depth);
    return;
  } else if (v_mat == 9) {
    base = TEAL;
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
        // Each hangs a finger off the board, and shades it.
        base *= 1.0 - 0.42 * max(rectangle(pt + vec2(-0.07, 0.03), vec2(0.15, 0.11), 0.07),
          rectangle(pt + vec2(-0.05, 0.21), vec2(0.037, 0.12 + style * 0.08), 0.05));
        base = mix(base, PAINT, steel);
        base = mix(base, style > 0.65 ? ORANGE : vec3(0.093, 0.109, 0.118), tool);
      }
    } else if (size.y > 2.8 && n.y < -0.5) {
      float rib = abs(fract(p.x * 7.0) - 0.5);
      base *= 0.9 + 0.10 * smoothstep(0.0, 0.2, rib);
      lean.x += (fract(p.x * 7.0) < 0.5 ? 1.0 : -1.0) * 0.3 * (1.0 - smoothstep(0.02, 0.08, rib)) * min(1.0, 0.01 / aa);
    }
    base *= 0.96 + 0.06 * dirt + 0.6 * grain;
    polish = 0.52 + 0.12 * dirt;
  } else if (v_mat == 10) {
    base = vec3(0.145, 0.162, 0.172) * (1.0 + grain + 0.09 * rough);
    polish = 0.7;
  }

  vec4 baked = texture(u_ambient, v_light / vec2(textureSize(u_ambient, 0)));
  vec3 lightly = baked.gba * baked.gba; // stored as square roots
  vec3 m = normalize(n + side * lean.x + rise * lean.y);
  vec3 albedo = linear(base);
  // Pale walls send light into their own corners, tinted by them (Jimenez et al., 2016).
  vec3 open = baked.r / (1.0 - 0.9 * albedo * (1.0 - baked.r));
  float direct = max(0.0, dot(m, u_sun)) * daylight(p) * sunbeam(p, 0.5 * aa);
  // Relief takes the light of the windows from one side.
  vec3 west = normalize(vec3(-5.95, p.y < 4.0 ? -0.1 : 7.9, 2.15) - p);
  float raking = clamp(1.0 + 1.2 * dot(m - n, west), 0.3, 1.9);
  vec3 arriving = mix(vec3(0.170, 0.165, 0.155), vec3(0.225, 0.243, 0.257), 0.5 + 0.5 * m.z) * open;
  arriving += vec3(2.55, 3.0, 3.45) * lightly.r * raking;
  arriving += vec3(0.86, 0.71, 0.52) * lightly.g * mix(1.0, open.r, 0.6);
  arriving += vec3(1.65, 1.50, 1.20) * lightly.b * (1.0 + 0.6 * dot(m - n, vec3(0.0, 0.0, 1.0)));
  arriving += vec3(3.92, 2.82, 1.65) * direct;
  vec3 radiance = albedo * arriving;
  polish = clamp(polish, 0.12, 1.0);
  vec3 mirrored = reflect(-eye, m);
  radiance += sheen(polish, max(0.0, dot(m, eye))) * mix(0.35, 1.0, baked.r)
    * surroundings(p, mirrored, 0.9 * polish * polish);
  // The sun itself, wide and faint on whatever is not polished.
  float gloss = 2.0 / (polish * polish * polish * polish) - 2.0;
  radiance += vec3(3.9, 2.8, 1.6) * direct * 0.007 * (gloss + 2.0) * pow(max(1e-4, dot(mirrored, u_sun)), gloss * 0.25);

  // Project a soft, height-dependent contact on the actual surface below.
  float up = u_drone.z - p.z;
  radiance *= aircraftShadow(p, n, direct);
  if (n.z > 0.0 && up >= 0.0 && up < 2.8) {
    float r = length(p.xy - u_drone.xy);
    // On the ground the shadow of the aircraft already has its own contact.
    float depth = 0.61 * exp(-up * 1.5) * (1.0 - exp(-up * 9.0));
    radiance *= 1.0 - depth * (1.0 - smoothstep(0.045, 0.11 + 0.26 * up, r));
  }
  color = vec4(screen(radiance), depth);
}`,sa={shade:[ra,aa],room:[ra,oa]},ca=[`${P}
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
}`,`${P}${F}${L}${ia}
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
    visibility = texture(u_shadow, uv) * sunbeam(v_world, 0.0);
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
}`],la=850,ua=12,da=14,eo=.13,to=108,no=82;function ro(e,t,n,r,i,a=26e3){let[o=0,s=0,c=1,l=1]=r,u=1/(t*c),d=io(e,t,n),f=Array.from({length:256},()=>[]),p=[];for(let e=1;e<n-1;e++)for(let n=1;n<t-1;n++){let r=e*t+n,i=d[r];i<=0||(i>d[r-t-1]&&i>d[r-t]&&i>d[r-t+1]&&i>d[r-1]&&i>=d[r+1]&&i>=d[r+t-1]&&i>=d[r+t]&&i>=d[r+t+1]?f[Math.min(255,i/9|0)]?.push(r):n%3==0&&e%3==0&&p.push(r))}let m=Math.ceil(t*u/7)+2,h=new Int32Array(m*(Math.ceil(n/(t*l*7))+2)).fill(-1),g=[],_=[],v=[],y=(e,t)=>{let n=1;for(;n<7&&d[e+n*t]>0;)n++;return n-1},b=e=>{let r=e%t,a=(e-r)/t;if(Math.hypot(((r+.5)/t-o)/c,(s-(a+.5)/n)/l)>la)return;r+=y(e,1)-y(e,-1)>>1,a+=y(e,t)-y(e,-t)>>1;let d=a*t+r,f=((r+.5)/t-o)/c,p=(s-(a+.5)/n)/l;if(f>i.west&&f<i.east&&p>i.south&&p<i.north)return;let b=y(d,1)+y(d,-1)+1,x=y(d,t)+y(d,-t)+1,S=(y(d,t+1)+y(d,-t-1)+1)*Math.SQRT2,C=(y(d,t-1)+y(d,1-t)+1)*Math.SQRT2,w=Math.min(5,Math.max(1.3,(Math.min(b,x,S,C)+Math.min(Math.max(b,x),Math.max(S,C),Math.max(Math.min(b,x),Math.min(S,C))))/4*u)),T=Math.floor(r*u/7)+1,E=Math.floor(a/(t*l)/7)+1;for(let e=E-1;e<=E+1;e++)for(let t=T-1;t<=T+1;t++)for(let n=h[e*m+t];n>=0;n=g[n/4]){let e=(w+_[n+2])*(2/3);if((f-_[n])**2+(p-_[n+1])**2<e*e)return}g.push(h[E*m+T]),h[E*m+T]=_.length,v.push(_.length),_.push(f,p,w,(Math.imul(r,0x9e3779b1)^Math.imul(a+1,0x85ebca6b))>>>8)};for(let e=255;e>=0;e--)for(let t of f[e])b(t);for(let e of p)b(e);let x=e=>_[e]**2+_[e+1]**2;v.sort((e,t)=>x(e)-x(t));let S=Math.min(a,v.length),C=new Float32Array(S*4);for(let e=0;e<S;e++){let t=v[e];C.set([_[t],_[t+1],_[t+2],_[t+3]/2**24],e*4)}return C}function io(e,t,n){let r=new Uint8Array(t*n);for(let t=0;t<r.length;t++)r[t]=77*e[t*4]+150*e[t*4+1]+29*e[t*4+2]>>8;let i=new Int16Array(t*n),a=new Int32Array(t);for(let e=-12;e<n;e++){let s=e+ua,c=e-ua-1;if(s<n&&o(s,1),c>=0&&o(c,-1),e<0)continue;let l=Math.min(n-1,s)-Math.max(0,e-ua)+1,u=0,d=0,f=0;for(let n=-12;n<t;n++){if(n+ua<t&&(u+=a[n+ua],d++,f=1/(d*l)),n-ua-1>=0&&(u-=a[n-ua-1],d--,f=1/(d*l)),n<0)continue;let o=u*f,s=e*t+n;i[s]=Math.max(Math.min(to,o-Math.max(da,o*eo)),no)-r[s]}}function o(e,n){for(let i=0;i<t;i++)a[i]=a[i]+n*r[e*t+i]}let s=new Int16Array(t*n);for(let e=1;e<s.length-1;e++)s[e]=i[e-1]+i[e]+i[e+1];let c=new Int16Array(t*n);for(let e=t+1;e<c.length-t-1;e++)c[e]=s[e-t]+s[e]+s[e+t];return c}var ao=4096,oo=1.344,so=0,R=1,co=2,z=3,lo=4,uo=6,es=8,ts=10,ns=12,rs=14,is=16,as=[.092,0,.95],os=[.09,.008,.525],ss=[.082,0,.1],cs=[.184,-.012,1.415],ls=[.21,-.02,1.13],us=[.224,0,.845],ds=[0,-.01,1.08],ec=[0,0,1.5],tc=.13,nc=-.07,rc=.08,ic=.5,ac=1,oc=0,sc=1,B=2,cc=3,lc=4,uc=5,dc=0xe56a1c,el=0xb4501a,tl=5264474,nl=3685442,rl=3096902,il=4019029,al=1777185,ol=0xa3906a,sl=0xc9b588,cl=0xc28a68,ll=0xa66e56,ul=3877408,dl=7623994,eu=2367775,tu=7173988,nu=0xa4abb0,ru=0xd3d7d2,V=(e,t,n=1)=>[e[0]+t[0]*n,e[1]+t[1]*n,e[2]+t[2]*n],iu=(e,t)=>A(V(e,t,-T(e,t))),H=(e,t,n)=>{let r=Math.min(1,Math.max(0,(n-e)/(t-e)));return r*r*(3-2*r)},U=e=>()=>[e,e,0],au=(e,t,n,r)=>([,,i])=>[e,t,H(n,r,i)];function ou(e,t){let n=Math.min(1,Math.max(0,t))*(e.length-1),r=Math.min(Math.floor(n),e.length-2),i=n-r,[a,o,s,c]=[-1,0,1,2].map(t=>e[Math.min(e.length-1,Math.max(0,r+t))]);return o.map((e,t)=>{let[n,r,o]=[a[t],s[t],c[t]];return e+.5*i*(r-n+i*(2*n-5*e+4*r-o+i*(3*(e-r)+o-n)))})}function W(e,t=1,n=1){return(r,i,a=0)=>{let[o,s,c,l,u,d]=ou(e,r),[f,p]=[Math.cos(2*Math.PI*i),Math.sin(2*Math.PI*i)],m=(e,n)=>Math.sign(e)*Math.abs(e)**t*(Math.max(0,n)+a);return[n*(o+m(f,l)),s+m(p,p>0?u:d),c]}}var su=(e,t,n)=>(r,i,a=0)=>{let o=2*Math.PI*i;return e(r,i,a+t*Math.sin(2*Math.PI*n*r+1.9*Math.sin(o+.6)+.8*Math.sin(2*o))*H(0,.15,Math.min(r,1-r)))};function cu(e,t=-.02){let n=t=>ou(e,t).slice(0,3);return(r,i)=>{let[,,,a,o]=ou(e,r),s=n(r),c=A(V(n(r+.02),n(r-.02),-1)),l=iu([s[0],s[1]-t,Math.max(0,s[2]-1.36)*2.5],c),u=2*Math.PI*i;return V(V(s,O(c,l),a*Math.cos(u)),l,o*Math.sin(u))}}function lu(){let e=new Map,t=[],n=(n,r,i,a,o)=>{let{rows:s,cols:c,along:l=[0,1],around:u,raise:d=0}=r,[f,p]=u??[0,1],m=e=>l[0]+(l[1]-l[0])*e/s,h=e=>f+(p-f)*e/c,[g,_]=[m(s/2),h(c/2)],v=n(g,_),y=O(V(n(g,_+.01),v,-1),V(n(g+.01,_),v,-1)),b=T(y,V(v,n(g,_+.5),-1))>0,x=[];for(let r=0;r<=s;r++){let l=Array.from({length:u?c+1:c},(t,l)=>{let f=u&&(l===0||l===c||r===0||r===s),p=n(m(r),h(l),f?.0015:d),g={p,n:[0,0,0],tint:typeof i==`number`?i:i(p,m(r)),stuff:a,index:0},[_,v,y]=o(p),b=Math.round(y*24)/24,x=`${_} ${v} ${b}`,S=e.get(x)??{a:_,b:v,k:b,part:uu(b>.5?v:_),skin:[]};return S.skin.push(g),e.set(x,S),g});x.forEach((e,n)=>{if(u&&n===c)return;let r=(n+1)%l.length,[i,a,o]=[x[r],l[r],l[n]];t.push(b?[e,i,a]:[e,a,i],b?[e,a,o]:[e,o,a])}),x=l}},r=e=>e[2]>.95?[so,R,H(.97,1.14,e[2])]:[so,lo+ +(e[0]>0),.92*H(.98,.86,e[2])*H(0,.07,Math.abs(e[0]))],i=su(W([[0,.004,.842,.178,.12,.13],[0,.004,.855,.198,.138,.147],[0,.002,.93,.188,.13,.137],[0,-.004,1,.168,.111,.114],[0,-.006,1.08,.171,.122,.113],[0,-.004,1.18,.182,.131,.115],[0,0,1.28,.192,.132,.118],[0,0,1.37,.19,.118,.116],[0,-.004,1.43,.16,.092,.1],[0,-.006,1.47,.11,.072,.082],[0,0,1.5,.082,.068,.076],[0,.006,1.54,.077,.074,.074],[0,.006,1.545,.066,.062,.062]],.88),.0035,3.5);n(i,{rows:18,cols:20},dc,sc,r),n(i,{rows:15,cols:2,along:[2/18,17/18],around:[.243,.257],raise:.004},el,B,r);for(let e of[.165,.335])n(i,{rows:3,cols:2,along:[6/18,.5],around:[e-.006,e+.006],raise:.004},el,B,r);n(i,{rows:2,cols:16,along:[.22,.29],raise:.012},al,B,r),n(i,{rows:2,cols:2,along:[.21,.3],around:[.22,.28],raise:.024},eu,B,r);for(let e of[0,1]){let t=e?1:-1,r=su(W([[.086,0,.965,.082,.08,.088],[.088,0,.88,.094,.09,.106],[.09,.002,.78,.093,.095,.102],[.09,.006,.66,.081,.086,.084],[.09,.01,.56,.071,.077,.069],[.09,.01,.5,.067,.073,.066],[.088,.002,.4,.065,.062,.073],[.086,-.002,.29,.063,.057,.073],[.084,0,.19,.058,.057,.065],[.083,.002,.125,.064,.07,.076],[.083,.002,.118,.054,.058,.064]],1,t),.0032,4.5),i=t=>t[2]>.72?[so,lo+e,H(.99,.86,t[2])]:[lo+e,uo+e,H(.585,.465,t[2])];n(r,{rows:15,cols:12},tl,oc,i),n(r,{rows:4,cols:4,along:[5/15,.6],around:[1/12,5/12],raise:.004},nl,B,i),n(r,{rows:2,cols:2,along:[.2,5/15],around:[-1/12,1/12],raise:.01},tl,oc,i);let a=ss[0],o=([,t,n])=>n>.1?[es+e,uo+e,.9*H(.1,.17,n)]:[es+e,ts+e,H(.1,.16,t)];n(W([[a,.06,.002,0,0,0],[a,0,0,.04,.18,.07],[a,0,.006,.05,.206,.086],[a,0,.036,.052,.21,.088]],.86,t),{rows:3,cols:12},eu,lc,o);let s=W([[a,0,.034,.05,.206,.085],[a,0,.06,.049,.196,.083],[a,0,.084,.045,.15,.079],[a,0,.11,.042,.092,.069],[a,0,.14,.041,.06,.058],[a,0,.18,.04,.048,.05]],.9,t);n(s,{rows:7,cols:12},([,e,t])=>e>.15&&t<.07?eu:dl,lc,o);for(let e of[.42,.54,.66])n(s,{rows:2,cols:2,along:[e,e+.05],around:[.14,.36],raise:.006},sl,oc,o);let c=su(W([[.148,-.012,1.452,.006,.006,.006],[.16,-.012,1.446,.034,.042,.042],[.175,-.012,1.42,.053,.059,.061],[.186,-.013,1.37,.06,.062,.065],[.195,-.015,1.28,.057,.058,.062],[.204,-.019,1.19,.053,.053,.058],[.21,-.02,1.13,.052,.05,.057],[.214,-.016,1.05,.049,.048,.052],[.22,-.006,.96,.043,.043,.043],[.223,0,.9,.039,.039,.039],[.223,0,.894,.03,.03,.03]],1,t),.0038,4.5),l=t=>t[2]>1.3?[R,ns+e,H(1.485,1.41,t[2])]:[ns+e,rs+e,H(1.185,1.075,t[2])];n(c,{rows:14,cols:11},dc,sc,l),n(c,{rows:2,cols:11,along:[.84,.985],raise:.004},el,B,l);let[u,d,f]=us;n(W([[u,d,f+.06,.028,.022,.022],[u,d,f+.01,.026,.021,.021]],1,t),{rows:1,cols:7},cl,cc,U(rs+e));let p=[[u,d,f+.05,.012,.014,.014],[u,d,f+.043,.027,.034,.03],[u,d,f+.015,.036,.042,.036],[u,d,f-.02,.034,.04,.034],[u,d,f-.045,.02,.024,.02]],m=U(is+e);n(W(p,.8,t),{rows:5,cols:9},([,e])=>e>.015?cl:al,cc,m);let h=e=>W(e.map(([e,t])=>[u,d,f+e,t,t,t]),1,t);n(h([[.092,.004],[.086,.018],[.04,.014],[-.11,.015],[-.12,.006]]),{rows:4,cols:6},eu,lc,m);let g=h([[-.11,.0095],[-1,.0065]]);n(g,{rows:1,cols:5,along:[0,.4]},el,uc,m),n(g,{rows:1,cols:5,along:[.4,1]},nu,uc,m),n(h([[-.925,.006],[-.9319999999999999,.032],[-.94,.006]]),{rows:2,cols:7},eu,lc,m),n(cu([[t*.07,-.125,1.44,.026,.008],[t*.084,-.075,1.492,.03,.01],[t*.096,0,1.49,.031,.011],[t*.106,.085,1.42,.031,.011],[t*.11,.122,1.32,.029,.01],[t*.123,.12,1.22,.022,.009],[t*.163,.085,1.13,.012,.004],[t*.182,-.02,1.08,.01,.003],[t*.13,-.13,1.05,.01,.003]]),{rows:13,cols:5},al,B,U(R))}n(cu([[-.11,.129,1.315,.01,.007],[0,.139,1.31,.01,.007],[.11,.129,1.315,.01,.007]]),{rows:3,cols:4},al,B,U(R)),n(cu([[-.066,.058,1.488,0,0],[-.09,.008,1.5,.026,.013],[-.066,-.072,1.503,.038,.025],[0,-.104,1.5,.044,.032],[.066,-.072,1.503,.038,.025],[.09,.008,1.5,.026,.013],[.066,.058,1.488,0,0]]),{rows:12,cols:7},el,sc,U(R)),n(W([[0,0,1.47,.056,.05,.06],[0,.008,1.57,.054,.05,.06]]),{rows:2,cols:10},cl,cc,au(R,z,1.47,1.55));let a=W([[0,.022,1.512,.02,.04,.02],[0,.02,1.522,.042,.073,.045],[0,.018,1.55,.058,.081,.072],[0,.014,1.585,.068,.082,.088],[0,.01,1.625,.074,.082,.096],[0,.008,1.67,.075,.084,.098],[0,.008,1.71,.066,.074,.086]]),o=(e,t,n)=>{let[r,i,o]=a(e,t,n);return[r,i+.026*(H(1.555,1.58,o)*H(1.64,1.585,o)*H(.052,0,Math.abs(t-.25))),o]};n(o,{rows:11,cols:20},cl,cc,U(z)),n(o,{rows:1,cols:4,along:[.34,.375],around:[.205,.295]},ll,cc,U(z)),n(a,{rows:5,cols:10,along:[.33,.9],around:[.49,1.01],raise:.012},ul,lc,U(z)),n(a,{rows:2,cols:10,along:[.6,.74],around:[.02,.48],raise:.012},eu,uc,U(z));for(let e of[-1,1])n(W([[.072,.004,1.58,.003,.005,.005],[.077,0,1.594,.009,.011,.01],[.08,-.004,1.617,.009,.014,.013],[.076,-.005,1.632,.004,.007,.007]],1,e),{rows:3,cols:6},cl,cc,U(z));let s=W([[0,.006,1.668,.078,.088,.1],[0,.004,1.652,.148,.162,.166],[0,.004,1.656,.153,.167,.171],[0,.005,1.671,.118,.13,.136],[0,.006,1.68,.088,.099,.111],[0,.006,1.705,.084,.095,.106],[0,.005,1.74,.077,.087,.097],[0,.004,1.765,.052,.06,.068],[0,.003,1.773,.006,.006,.006]]);n((e,t,n)=>{let[r,i,a]=s(e,t,n);return[r,i,a+H(.09,.17,Math.hypot(r,i))*(.012*Math.cos(4*Math.PI*t)+.004*Math.sin(10*Math.PI*t)-.004)]},{rows:14,cols:18},ol,B,U(z)),n(s,{rows:1,cols:18,along:[.52,.62],raise:.004},dc,oc,U(z));let c=U(co),l=W([[0,-.195,1.035,.09,.05,.05],[0,-.195,1.045,.118,.076,.07],[0,-.195,1.12,.13,.084,.086],[0,-.195,1.24,.135,.084,.092],[0,-.19,1.36,.13,.08,.084],[0,-.18,1.45,.112,.07,.07]],.62);n(l,{rows:8,cols:16},rl,B,c),n(l,{rows:5,cols:6,along:[.22,.62],around:[.61,.89],raise:.024},il,B,c),n(l,{rows:2,cols:6,along:[.6,.64],around:[.61,.89],raise:.016},ru,B,c);let u=[[0,-.18,1.425,.1,.06,.07],[0,-.18,1.43,.126,.08,.094],[0,-.18,1.462,.129,.08,.096],[0,-.176,1.496,.11,.066,.078],[0,-.172,1.51,.05,.03,.034]];n(W(u,.66),{rows:7,cols:14},il,B,c),n(W(u,.66),{rows:1,cols:14,along:[.27,.32],raise:.004},al,B,c),n(cu([[-.034,-.176,1.5,.009,.004],[0,-.176,1.54,.009,.004],[.034,-.176,1.5,.009,.004]],-.2),{rows:5,cols:4},al,B,c);for(let e of[0,.5])for(let t of[.46,.72])n(l,{rows:2,cols:4,along:[t,t+.03],around:[e-.09,e+.09],raise:.006},al,B,c);for(let e of[0,1,2,3,4,5]){let t=e%3%2==(e<3?0:1)?.67:.83,r=(t,n)=>[...l(.68+.055*(e%3+t),n,.01),.0035,.0035];n(cu([r(0,t),r(1,1.5-t)],-.19),{rows:1,cols:3},dc,oc,c)}n((e=>W(e.map(([e,t])=>[.155,-.195,e,t,t,t])))([[1.06,.034],[1.24,.034],[1.262,.018],[1.29,.018],[1.291,.004]]),{rows:5,cols:8},(e,t)=>t>.45?eu:nu,uc,c);for(let e of[-1,1])n(W([[.14,-.195,1.05,.03,.04,.04],[.146,-.195,1.06,.048,.052,.052],[.148,-.195,1.165,.05,.054,.054],[.146,-.195,1.168,.03,.03,.03]],.8,e),{rows:3,cols:9},al,B,c);let d=W([[0,0,-.178,.008,.008,.008],[0,0,-.18,.047,.047,.047],[0,0,-.172,.054,.054,.054],[0,0,.172,.054,.054,.054],[0,0,.18,.047,.047,.047],[0,0,.178,.008,.008,.008]]),f=(e,t,n)=>{let[r,i,a]=d(e,t,n);return[a,r-.2,i+.985]};n(f,{rows:5,cols:11},tu,B,c);for(let e of[.43,.55])n(f,{rows:1,cols:11,along:[e,e+.018],raise:.004},al,B,c);for(let e of t){let[t,n,r]=e,i=O(V(n.p,t.p,-1),V(r.p,t.p,-1));for(let t of e)t.n=V(t.n,i)}let p=[],m=[],h=[],g=(e,...t)=>t.reduceRight((t,n)=>t*e+Math.round(n),0),_=[...e.values()].map(({a:e,b:t,k:n,part:r,skin:i})=>{for(let e of i){let{p:t,tint:n,stuff:i}=e,a=A(e.n),[o,s,c]=[16,8,0].map(e=>(n>>e&255)/255*63);e.index=p.length/3,p.push(...t),m.push(...a),h.push(0,0,0,g(64,o,s,c,63*rd(t,a,r)),0),h.push(g(128,(t[0]+.5)*127,(t[1]+.5)*127,Math.max(0,t[2])*63.5,i))}return{a:e,b:t,k:n,part:r,end:p.length/3}});return{vertices:new Float32Array(h),indices:new Uint16Array(t.flat().map(e=>e.index)),place:new Float32Array(p),facing:new Float32Array(m),moves:_}}var uu=e=>e<2?0:e<4?e-1:(e<ns?3:5)+e%2,du=7,ed=[[so,0,0,.93,.15],[R,0,0,1.12,.145],[R,-.07,0,1.3,.125],[R,.07,0,1.3,.125],[co,0,-.195,1.13,.125],[co,0,-.19,1.28,.13],[co,0,-.18,1.41,.115],[co,-.1,-.2,.985,.06],[co,.1,-.2,.985,.06],[z,0,.01,1.6,.09],...[0,1].flatMap(e=>{let t=e?1:-1;return[[lo+e,t*.09,0,.8,.092],[lo+e,t*.09,.005,.65,.082],[uo+e,t*.089,0,.45,.068],[uo+e,t*.086,-.005,.27,.063],[es+e,t*.082,.05,.06,.05],[ns+e,t*.186,-.012,1.36,.062],[ns+e,t*.2,-.018,1.22,.056],[rs+e,t*.214,-.014,1.06,.05],[rs+e,t*.222,-.002,.92,.043]]})],td=[0,.002,1.655],nd=.16;function rd(e,t,n){let r=n===2&&e[2]<1.65?1-.45*H(1.5,1.64,e[2]):1;for(let[i,a,o,s,c]of ed){if(uu(i)===n)continue;let l=V([a,o,s],e,-1),u=Math.max(Math.hypot(...l),c);r*=1-.85*(c/u)**2*Math.max(0,T(t,l)/u+.15)}return Math.max(.1,r)}var id=([e,t,n,r],i)=>V(V(V(r,e,i[0]),t,i[1]),n,i[2]),ad;function od([e,t,n,r],i,a){ad??=lu();let{vertices:o,indices:s,place:c,facing:l,moves:u}=ad,d=Math.sin(n),f=Math.cos(n),p=([e,t,n])=>[e*f+t*d,t*f-e*d,n],m=[e,t,k(i,e,t)],h=dd(r,(e,t)=>{let n=V(m,p([e,t,0]));return k(i,n[0],n[1])-m[2]}).map(([e,t,n,r])=>[p(e),p(t),p(n),V(m,p(r))]),g=sd(h,a),[_,v,y]=id(h[z],td),[b,x,S]=a,C=0;for(let{a:e,b:t,k:n,part:r,end:i}of u){let a=h[t],[[s,u,d],[f,p,m],[w,T,E],[D,ee,te]]=h[e].map((e,t)=>V(e,V(a[t],e,-1),n)),ne=g[r];for(;C<i;C++){let e=C*3,t=c[e],n=c[e+1],r=c[e+2],i=s*t+f*n+w*r+D,a=u*t+p*n+T*r+ee,h=d*t+m*n+E*r+te,g=l[e],re=l[e+1],O=l[e+2],ie=s*g+f*re+w*O,ae=u*g+p*re+T*O,oe=d*g+m*re+E*O,se=1;if(ie*b+ae*x+oe*S>-.1){let e=(y-h)/S;if(e>.012){let t=i+e*b-_,n=a+e*x-v;se=Math.min(1,Math.max(0,(t*t+n*n)/(nd*nd)-.85)/.3)}for(let e=0;e<ne.length&&se>0;e+=4){let t=ne[e]-i,n=ne[e+1]-a,r=ne[e+2]-h,o=t*b+n*x+r*S;if(o<=0)continue;let s=(t*t+n*n+r*r-o*o)/ne[e+3];s<1.25&&(se*=Math.max(0,s-.65)/.6)}}let ce=Math.abs(ie)+Math.abs(ae)+Math.abs(oe)||1,k=ie/ce,le=ae/ce;if(oe<0){let e=(1-Math.abs(le))*(k<0?-1:1);le=(1-Math.abs(k))*(le<0?-1:1),k=e}o[C*6]=i,o[C*6+1]=a,o[C*6+2]=h,o[C*6+4]=Math.round((k+1)*255.5)+512*Math.round((le+1)*255.5)+262144*Math.round(63*se)}}return{vertices:o,indices:s}}function sd(e,t){let n=Array.from({length:du},()=>[]),r=ed.map(([t,n,r,i,a])=>({at:id(e[t],[n,r,i]),r:a,part:uu(t)}));for(let e of r){let i=new Set([e.part]);for(let{at:a,r:o,part:s}of r){if(i.has(s))continue;let r=V(e.at,a,-1),c=T(r,t);c<-1.8*o||T(r,r)-c*c>(1.12*e.r+1.8*o)**2||(i.add(s),n[s]?.push(...e.at,e.r**2))}}return n}var cd=(e,t,n,r,i)=>t+e*(r+e*(3*(n-t)-2*r-i+e*(2*(t-n)+r+i)));function ld(e,t,n,r,i){let a=V(t,e,-1),o=Math.min(Math.hypot(...a),n+r-.001),s=A(a),c=(n*n-r*r+o*o)/(2*o);return V(V(e,s,c),iu(i,s),Math.sqrt(Math.max(0,n*n-c*c)))}function ud(e,t,n){let r=[-Math.sin(e)*Math.cos(t),Math.cos(e)*Math.cos(t),-Math.sin(t)],i=iu([Math.cos(e)*Math.cos(n),Math.sin(e)*Math.cos(n),-Math.sin(n)],r);return[i,r,O(i,r)]}function dd(e,t){let n=[],r=e%1?1:0,i=(e+.25)%1,a=2*Math.PI*i,o=(e,[t,r,i],[a,o,s],c)=>{n[e]=[t,r,i,id([t,r,i,c],[-a,-o,-s])]},s=(e,t)=>id(n[e],t),c=(e,t,n,r,i,a)=>{let s=A(V(r,i,-1)),c=iu(a,s),l=O(s,c),u=A(V(t,n,-1)),d=iu([1,0,0],u),f=O(u,d),p=e=>id([c,l,s,[0,0,0]],[d[e],f[e],u[e]]);o(e,[p(0),p(1),p(2)],t,r)},l=[-1,1].map(e=>{let n=(i+(e>0?.5:0))%1,[a,o]=[.58,.94],s=e*.078,c=r?.3-oo*(n>o?n-1:n):.03-e*.05,l=0;if(r&&n>a&&n<=o){let e=(n-a)/(o-a);c=cd(e,.3-oo*a,.3+oo*(1-o),-.12,-.3),l=.05*Math.sin(Math.PI*e)}let u=.98*H(.26,.64,n)**1.7*(1-H(.64,.84,n)),d=r*(u-.33*H(.74,.92,n)*(1-H(.94,1,n))),f=Math.atan((t(s,c+tc)-t(s,c+nc))/.2),p=d>0?tc:nc,[m,h]=[Math.cos(d-f),Math.sin(d-f)],g=Math.max(0,d-ic),_=t(s,c+p)+l-.006+rc*Math.sin(g);return c+=rc*(1-Math.cos(g)),{side:e,ankle:[s,c+p-p*m+ss[2]*h,_+p*h+ss[2]*m],pitch:d,rise:f}}),[u,d]=[as[2]-os[2],os[2]-ss[2]],f=-.02*Math.sin(a),p=r?.917-.026*Math.cos(2*a-.13):.948;for(let{side:e,ankle:t}of l){let n=(u+d-.004)**2-t[1]**2-(t[0]-f-e*as[0])**2;p=Math.min(p,t[2]+Math.sqrt(Math.max(0,n)))}let m=(t(0,.4)-t(0,-.4))/.8;o(so,ud(-.09*Math.cos(a),.03,.05*Math.sin(a)),[0,0,as[2]],[f,0,p]);let h=ud(.1*Math.cos(a),.05+.04*r+.45*m,-.012*Math.sin(a));o(R,h,ds,s(so,ds)),o(co,h,ds,V(s(so,ds),[0,0,.005*Math.cos(2*a-.9)])),o(z,ud(.13*Math.sin(.7*e),.1,0),ec,s(R,ec));for(let[e,{side:n,ankle:a,pitch:f,rise:p}]of l.entries()){let l=([e,t,r])=>[n*e,t,r],m=A([n*.12,1,0]),h=[m[1],-m[0],0],g=s(so,l(as)),_=ld(g,a,u,d,m);c(lo+e,l(as),l(os),g,_,h),c(uo+e,l(os),l(ss),_,a,h);let v=e=>{let t=[m[0]*Math.cos(e),m[1]*Math.cos(e),-Math.sin(e)];return[h,t,O(h,t)]};o(es+e,v(f-p),l(ss),a);let y=[n*ss[0],tc,.02];o(ts+e,v(f-p-Math.min(ic,Math.max(0,f))),y,s(es+e,y));let b=(i+(n<0?.5:0)+.04)%1,x=r*Math.max(0,2*b-1),S=n*.32,C=x?cd(x,-.42200000000000004,.25,-.672,-.672):.25-oo*r*b,w=[S,C,t(S,C)+.1*Math.sin(Math.PI*x)-.01],T=[n*.26,r?.18+.18*Math.cos(2*Math.PI*b):.2,0];T[2]=w[2]+Math.sqrt(ac**2-(T[0]-S)**2-(T[1]-C)**2);let E=s(R,l(cs)),D=ld(E,T,cs[2]-ls[2],ls[2]-us[2],[n*.4,-1,-.6]),ee=A(O(V(D,E,-1),V(T,D,-1)));c(ns+e,l(cs),l(ls),E,D,ee),c(rs+e,l(ls),l(us),D,T,ee),c(is+e,l(us),l([us[0],us[1],us[2]-ac]),T,w,[1,0,0])}return n}var ef=[-.902,-.216,.374],tf=[9.6,[0,4,2]],nf=e=>new Float32Array(e.filter(e=>e[6]===8&&e[3]<0).flatMap(e=>[e[1],e[2],e[4],e[5]])),rf=1024,af=13;function of(e){let t=[],n=[],r=[],i=0,a=0,o=0;for(let s of e)for(let c of[0,1,2]){let l=+(c===0),u=c===2?1:2,d=s[l+3]-s[l],f=s[u+3]-s[u],p=Math.max(2,Math.ceil(d*af)+1),m=Math.max(2,Math.ceil(f*af)+1);for(let h of[-1,1]){let g=s[c+(h>0?3:0)];for(i+p>rf&&(i=0,a=o),o=Math.max(o,a+m);r.length<o;)r.push(new Uint8Array(rf));let _=[];for(let t of e){if(t===s||t[6]===7||t[6]===8||(t[c+(h>0?3:0)]-g)*h<=1e-4)continue;let e=Math.max(0,h*(t[c+(h>0?0:3)]-g)),n=t[l]-s[l],r=t[u]-s[u],i=t[l+3]-s[l],a=t[u+3]-s[u];if(e>1||n>d+1||i<-1||r>f+1||a<-1)continue;let o=Math.min(1,.1+.24*Math.sqrt((i-n)*(a-r)));_.push(n,r,i,a,e*e,1/(o*o))}for(let e=0;e<m;e++){let t=r[a+e],n=f*e/(m-1);for(let e=0;e<p;e++){let r=d*e/(p-1),a=1;for(let e=0;e<_.length;e+=6){let t=Math.max(0,_[e]-r,r-_[e+2]),i=Math.max(0,_[e+1]-n,n-_[e+3]),o=t*t+i*i+_[e+4],s=Math.max(0,1-o*_[e+5]);a=Math.min(a,1-.33*s**2-.41/(1+235*o))}t[i+e]=Math.round(255*a)}}let v=t.length/13;for(let e=0;e<4;e++){let n=e&1,r=e>>1,o=[s[0],s[1],s[2]];o[c]=g,o[l]=s[l]+d*n,o[u]=s[u]+f*r;let _=[0,0,0];_[c]=h,t.push(...o,..._,s[6],d*n,f*r,d,f,i+.5+(p-1)*n,a+.5+(m-1)*r)}let y=h===(c===1?-1:1)?[0,1,2,2,1,3]:[0,2,1,1,2,3];for(let e of y)n.push(v+e);i+=p}}let s=new Uint8Array(rf*o);for(let[e,t]of r.entries())s.set(t,e*rf);return{vertices:new Float32Array(t),indices:new Uint16Array(n),shade:s,width:rf,height:o,windows:nf(e)}}function sf(e,t,n,r,i,a){let o=[t[3]-t[0],t[4]-t[1],t[5]-t[2]],s=Math.min(r,.499*Math.min(...o)),c=e=>[0,s*.57,s,e-s,e-s*.57,e];for(let r=0;r<6;r++){let l=Math.floor(r/2),u=+(l===0),d=l===2?1:2,f=o[u],p=o[d],m=(n*24+r*4)*13,h=(t,n)=>e.vertices[m+t*13+11+n],g=i.length/13,_=!!(r&1)!=(l===1);for(let[e,n]of c(p).entries())for(let[m,v]of c(f).entries()){let c=[0,0,0];r&1&&(c[l]=o[l]),c[u]=v,c[d]=n;let y=c.map((e,t)=>e-Math.max(s,Math.min(e,o[t]-s))),b=Math.hypot(...y),x=y.map(e=>e/b),S=c.map((e,n)=>t[n]+e+x[n]*(s-b));if(i.push(...S,...x,t[6],v,n,f,p,h(0,0)+(h(1,0)-h(0,0))*v/f,h(0,1)+(h(2,1)-h(0,1))*n/p),m>0&&e>0){let t=g+e*6+m;_?a.push(t-7,t-6,t-1,t-1,t-6,t):a.push(t-7,t-1,t-6,t-6,t-1,t)}}}}function cf(e,t){let n=Array.from(e.vertices),r=[];for(let[i,a]of t.entries()){let t=i*24*13,o=a[6];if(o===15||o===16||o===23||o===31||o===28){sf(e,a,i,o===23?.065:o===15?.067:o===16?.036:.012,n,r);continue}if(a[6]===30)for(let e=0;e<24;e++){let r=t+e*13;if(n[r+2]>3.5)continue;let i=n[r],a=Math.sqrt(Math.max(0,1.96-i*i));n[r+2]=2.09+a,e>=16&&e<20&&(n[r+3]=-i/1.4,n[r+5]=-a/1.4)}if(a[6]!==32){r.push(...e.indices.subarray(i*36,i*36+36));continue}let s=(a[0]+a[3])/2,c=(a[1]+a[4])/2,l=s-a[0],u=a[5]-a[2],d=e.vertices.subarray(t+273-2,t+273);for(let e=0;e<42;e++){let t=(e+1)/42,i=e*2.39996+s*c,o=Math.cos(i),f=Math.sin(i),p=l*.96*Math.sqrt(t),m=(.99-.72*t)*(.81+.19*Math.sin(1.45*e+c));for(let e=0;e<=9;e++){let i=e/9,h=Math.sin(Math.PI*i),g=a[2]+u*(m*i+.43*t*h),_=u*(m+Math.PI*.43*t*Math.cos(Math.PI*i)),v=Math.hypot(_,p),y=n.length/13;for(let e of[-1,0,1]){let t=e*l*(.01+.17*h**.8*Math.min(1,i*i*6));n.push(s+o*p*i-f*t,c+f*p*i+o*t,Math.max(a[2],g-Math.abs(t)*.44),-o*_/v-f*e*.42,-f*_/v+o*e*.42,p/v,32,(e+1)/2,i,1,1,...d)}if(e>0)for(let e of[y-3,y-2])r.push(e,e+3,e+1,e+1,e+3,e+4,e,e+1,e+3,e+1,e+4,e+3)}}}if(n.length/13>65536)throw Error(`Indoor index overflow`);e.vertices=new Float32Array(n),e.indices=new Uint16Array(r)}var lf=2.5,uf=.012,[df,ep,tp]=[0,7,8],np=[1.6,2.2,14];function rp(e,t,n,r,i,a,o){let s=1/(i||1e-9),c=1/(a||1e-9),l=1/(o||1e-9);for(let i=0;i<e.length;i+=6){let a=(e[i]-t)*s,o=(e[i+3]-t)*s,u=Math.min(a,o),d=Math.max(a,o);if(d<=0||u>=1)continue;let f=(e[i+1]-n)*c,p=(e[i+4]-n)*c;if(u=Math.max(u,Math.min(f,p)),d=Math.min(d,Math.max(f,p)),u>=d)continue;let m=(e[i+2]-r)*l,h=(e[i+5]-r)*l;if(Math.max(0,u,Math.min(m,h))<Math.min(1,d,Math.max(m,h)))return!0}return!1}var ip=e=>Float64Array.from(e.flatMap(e=>e.slice(0,6)));function ap(e,t){let n=[],r=e.find(e=>e[6]===df);if(!r)return n;let i=[];for(let t of e){let[e,a,o]=[t[3]-t[0],t[4]-t[1],t[5]-t[2]];if(t[6]===ep&&n.push({at:[t[0]+e/2,t[1]+a/2,t[2]-uf],front:[0,0,-1],area:e*a,channel:2}),t[6]!==tp)continue;let s=e<a?0:1,c=Math.sign((r[s]+r[s+3])/2-t[s]),l=s?[0,c,0]:[c,0,0];i.push({box:t,axis:s,front:l});let u=s?e:a,[d,f]=[Math.ceil(u/1.5),Math.ceil(o/1.2)];for(let e=0;e<d*f;e++){let r=u*(e%d+.5)/d,i=t[c>0?s+3:s]+c*uf,a=t[2]+o*(Math.floor(e/d)+.5)/f,p=s?[t[0]+r,i,a]:[i,t[1]+r,a];n.push({at:p,front:l,area:u*o/(d*f),channel:0})}}let[a,o,s]=ef,c=r[5]+uf,l=(e,n)=>i.some(({box:r,axis:i,front:l})=>{let u=(r[i]-(i?n:e))/ef[i],[d,f]=[i?e+u*a:n+u*o,c+u*s],p=1-i;return u>0&&l[i]*ef[i]<0&&d>r[p]&&d<r[p+3]&&f>r[2]&&f<r[5]&&!rp(t,e,n,c,u*a,u*o,u*s)}),[u,d]=[r[3]-r[0],r[4]-r[1]],[f,p]=[Math.ceil(u/1.6),Math.ceil(d/1.6)];for(let e=0;e<f*p;e++){let[t,i]=[r[0]+u*(e%f+.5)/f,r[1]+d*(Math.floor(e/f)+.5)/p],a=0;for(let e=0;e<16;e++)a+=+l(t+u*((e&3)-1.5)/(4*f),i+d*((e>>2)-1.5)/(4*p));a&&n.push({at:[t,i,c],front:[0,0,1],area:u*d*a/(16*f*p),channel:1})}return n}function op(e,{vertices:t,shade:n,width:r,height:i}){let a=e.filter(e=>{let[,t=0]=[e[3]-e[0],e[4]-e[1],e[5]-e[2]].sort((e,t)=>t-e);return e[6]!==ep&&e[6]!==tp&&t>.25}),o=e.find(e=>e[6]===df),s=ap(e,ip(a)),c=new Uint8Array(r*i*4);for(let e=0;e<n.length;e++)c[4*e]=n[e];for(let e=0;e<t.length;e+=52){let n=(n,r)=>t[e+n*13+r];if(!o||n(0,6)===ep||n(0,6)===tp)continue;let[i,l,u]=[n(0,3),n(0,4),n(0,5)],[d,f]=[n(3,9),n(3,10)],[p,m]=[+!!i,u?1:2],h=[0,0,0],g=(e,t)=>{for(let e of[0,1,2])h[e]=n(0,e)+uf*n(0,3+e);h[p]+=Math.min(Math.max(e*d,Math.min(uf,d/2)),d-Math.min(uf,d/2)),h[m]+=Math.min(Math.max(t*f,Math.min(uf,f/2)),f-Math.min(uf,f/2))};if(g(.5,.5),h[0]<o[0]||h[0]>o[3]||h[1]<o[1]||h[1]>o[4]||h[2]<o[5])continue;let _=n(0,0)*i+n(0,1)*l+n(0,2)*u,v=(e,t,n)=>e*i+t*l+n*u-_>uf,y=ip(a.filter(e=>v(e[0],e[1],e[2])||v(e[3],e[4],e[5]))),b=s.filter(({at:e})=>v(...e)),[x,S]=[Math.ceil(d*lf)+1,Math.ceil(f*lf)+1],C=new Float32Array(x*S*3),w=[],T=[];for(let e=0;e<x*S;e++){g(e%x/(x-1),Math.floor(e/x)/(S-1));let[t,n,r]=h;if(rp(y,t,n,r,i*1e-4,l*1e-4,u*1e-4))T.push(e);else{w.push(e);for(let{at:a,front:o,area:s,channel:c}of b){let d=a[0]-t,f=a[1]-n,p=a[2]-r,m=d*i+f*l+p*u,h=-(d*o[0]+f*o[1]+p*o[2]);if(m<=0||h<=0)continue;let g=d*d+f*f+p*p,_=np[c]*s*m*h/(g*(Math.PI*g+s));_<.001||rp(y,t,n,r,d,f,p)||(C[3*e+c]=C[3*e+c]+_)}}}for(let e of T){let t=t=>(t%x-e%x)**2+(Math.floor(t/x)-Math.floor(e/x))**2,n=w.reduce((e,n)=>t(n)<t(e)?n:e,w[0]??e);C.copyWithin(3*e,3*n,3*n+3)}let E=4*((n(0,12)-.5)*r+n(0,11)-.5),[D,ee]=[n(1,11)-n(0,11),n(2,12)-n(0,12)];for(let e=0;e<=ee;e++){let t=e/ee*(S-1),n=Math.min(S-2,Math.floor(t));for(let i=0;i<=D;i++){let a=i/D*(x-1),o=Math.min(x-2,Math.floor(a)),s=3*(n*x+o);for(let l=0;l<3;l++){let u=C[s+l]*(o+1-a)+C[s+3+l]*(a-o),d=s+3*x+l,f=C[d]*(o+1-a)+C[d+3]*(a-o);c[E+4*(e*r+i)+1+l]=255*Math.sqrt(Math.min(1,u+(f-u)*(t-n)))+.5}}}}return c}var sp=[960,540],cp=8,lp=2048,up=260,dp=52,em=1536,tm=1024,nm=[{heart:[.021,.027,.013],sheet:[0,2]},{heart:[.02,.032,.013],sheet:[2,1]},{heart:[.036,.04,.018],sheet:[3,1]}],rm={neo:{bend:0,chip:[.34,0,.13,.012]},whoop:{bend:.3,chip:[.5,.0025,.3,.035]},eye:{bend:0,chip:[0,0,0,.008]}},im=1/160,am=90,om={woods:0,cobre:1,alba:2,salina:3};function G(e,[t,n]){let r=y(e,t,n);if(!e.getProgramParameter(r,e.LINK_STATUS))throw Error(e.getProgramInfoLog(r)??`link`);let i=new Map;return{use:()=>e.useProgram(r),at:t=>(i.has(t)||i.set(t,e.getUniformLocation(r,t)),i.get(t)??null),dispose:()=>e.deleteProgram(r)}}function sm(e,t,n){e.uniform1i(t.at(`u_weather`),{day:0,front:1,mist:2,rain:3}[n.sky??`day`]),e.uniform3fv(t.at(`u_viewOrigin`),n.at),e.uniform1f(t.at(`u_time`),(n.time??0)+(n.preflight??0))}function K(e,t,n){let r=e.createTexture();e.activeTexture(e.TEXTURE0+t),e.bindTexture(e.TEXTURE_2D,r);let i=[[e.TEXTURE_MIN_FILTER,n],[e.TEXTURE_MAG_FILTER,n===e.NEAREST?e.NEAREST:e.LINEAR],[e.TEXTURE_WRAP_S,e.CLAMP_TO_EDGE],[e.TEXTURE_WRAP_T,e.CLAMP_TO_EDGE]];for(let[t,n]of i)e.texParameteri(e.TEXTURE_2D,t,n);return r}function q(e,t,n,r=e.STATIC_DRAW){let i=e.createBuffer();return e.bindBuffer(t,i),e.bufferData(t,n,r),i}function cm(e){let t=[0,0,0,0];for(let n=0;n<e.length;n+=116){for(let r of[0,1,2])t[r]+=(e[n+r]/255)**2.2;t[3]+=e[n+3]/255}return t.map(t=>t*116/e.length)}function J(e,t,n,r,i,a=0){e.enableVertexAttribArray(t),e.vertexAttribPointer(t,n,e.FLOAT,!1,r,i),e.vertexAttribDivisor(t,a)}function lm(e,t,n,r){if(r){e.uniform4f(t.at(`u_aircraft`),...r.centre,de(!!r.view.observer?.whoop).guard),e.uniformMatrix3fv(t.at(`u_body`),!1,r.basis);return}let{guard:i,bottom:a}=de(!!n.whoop),[o,s,c]=n.drone,l=Math.hypot(n.r[0],n.r[1])||1,[u,d]=[n.r[0]/l,n.r[1]/l];e.uniform4f(t.at(`u_aircraft`),o,s,c+a,i),e.uniformMatrix3fv(t.at(`u_body`),!1,[u,d,0,-d,u,0,0,0,1])}function um(e,{sun:t,workshop:n,site:r},i,a){let o=G(e,ca),s=ne(ef,...tf),c=nf(n),l=new Float32Array(8),u=t=>{let{vertices:n,indices:r,opaque:i}=cn(t),a=e.createVertexArray();return e.bindVertexArray(a),q(e,e.ARRAY_BUFFER,n),q(e,e.ELEMENT_ARRAY_BUFFER,r),J(e,0,3,48,0),J(e,1,3,48,12),J(e,2,3,48,24),J(e,3,1,48,36),J(e,4,2,48,40),{vao:a,opaque:i,props:r.length-i}},d=new Map;return(n,f,p)=>{let{centre:m,basis:h,turns:g,view:_}=n,{observer:v,workshop:y}=_;if(!v)return;let{whoop:b,shafts:x}=v,S=d.get(b)??u(b);d.set(b,S),e.bindVertexArray(S.vao),o.use(),sm(e,o,_),e.uniform1i(o.at(`u_site`),om[r]),e.uniformMatrix4fv(o.at(`u_vp`),!1,f),e.uniformMatrix3fv(o.at(`u_body`),!1,h),e.uniformMatrix4fv(o.at(`u_light`),!1,y?s:i),e.uniformMatrix4fv(o.at(`u_focus`),!1,a),e.uniform3fv(o.at(`u_sun`),y?ef:t),y&&e.uniform4fv(o.at(`u_windows[0]`),_.interior===`garage`?l:c),e.uniform3fv(o.at(`u_eye`),v.eye),e.uniform3fv(o.at(`u_centre`),m),e.uniform4fv(o.at(`u_turns`),g),e.uniform4fv(o.at(`u_hz`),x),e.uniform2fv(o.at(`u_lens`),n.lens),e.uniform1i(o.at(`u_shadow`),y?10:4),e.uniform1i(o.at(`u_close`),6),e.uniform1i(o.at(`u_canopy`),5),e.uniform1i(o.at(`u_whoop`),+!!b),e.uniform1i(o.at(`u_indoor`),+!!y),e.uniform1f(o.at(`u_exposure`),y?dm(_.interior):p),e.enable(e.DEPTH_TEST),e.disable(e.CULL_FACE),e.drawElements(e.TRIANGLES,S.opaque,e.UNSIGNED_SHORT,0),e.depthMask(!1),e.enable(e.BLEND),e.blendFuncSeparate(e.SRC_ALPHA,e.ONE_MINUS_SRC_ALPHA,e.ZERO,e.ONE),e.drawElements(e.TRIANGLES,S.props,e.UNSIGNED_SHORT,S.opaque*2),e.disable(e.BLEND),e.depthMask(!0),e.bindVertexArray(null)}}function dm(e=`room`){return e===`room`?1.15:e===`garage`?1.04:.98}function eh(e,t,n){let{sun:r}=t,i=n===`room`?t.workshop:t.interiors?.[n]??[];if(!i.length)throw Error(`Empty workshop`);let a=of(i),o=op(i,a);n!==`room`&&cf(a,i);let s=e.createVertexArray();e.bindVertexArray(s);let c=q(e,e.ARRAY_BUFFER,a.vertices),l=q(e,e.ELEMENT_ARRAY_BUFFER,a.indices);J(e,0,3,52,0),J(e,1,3,52,12),J(e,2,1,52,24),J(e,3,4,52,28),J(e,4,2,52,44);let u=K(e,9,e.LINEAR);e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,a.width,a.height,0,e.RGBA,e.UNSIGNED_BYTE,o);let d=K(e,10,e.LINEAR),f=1536;e.texStorage2D(e.TEXTURE_2D,1,e.DEPTH_COMPONENT24,f,f),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_COMPARE_MODE,e.COMPARE_REF_TO_TEXTURE),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_COMPARE_FUNC,e.LEQUAL);let p=G(e,sa.shade),m=G(e,sa.room),h=ne(ef,...tf),g=e.createFramebuffer();e.bindFramebuffer(e.FRAMEBUFFER,g),e.framebufferTexture2D(e.FRAMEBUFFER,e.DEPTH_ATTACHMENT,e.TEXTURE_2D,d,0),e.drawBuffers([e.NONE]),e.readBuffer(e.NONE),e.viewport(0,0,f,f),e.enable(e.DEPTH_TEST),e.disable(e.CULL_FACE),e.clear(e.DEPTH_BUFFER_BIT),p.use(),e.uniformMatrix4fv(p.at(`u_vp`),!1,h),e.enable(e.POLYGON_OFFSET_FILL),e.polygonOffset(2.4,2),e.drawElements(e.TRIANGLES,a.indices.length,e.UNSIGNED_SHORT,0),e.disable(e.POLYGON_OFFSET_FILL),e.deleteFramebuffer(g),e.bindVertexArray(null);let _=a.indices.length;m.use(),e.uniformMatrix4fv(m.at(`u_light`),!1,h),e.uniform4fv(m.at(`u_windows[0]`),a.windows.length===8?a.windows:new Float32Array(8)),e.uniform1i(m.at(`u_room`),{room:0,loft:1,museum:2,garage:3}[n]),e.uniform3fv(m.at(`u_sun`),ef),e.uniform1i(m.at(`u_ambient`),9),e.uniform1i(m.at(`u_daylight`),10),e.uniform1i(m.at(`u_detail`),7),e.uniform1i(m.at(`u_dome`),14),e.uniform1f(m.at(`u_turn`),Math.atan2(r[0],r[1])-Math.atan2(ef[0],ef[1])),e.uniform1f(m.at(`u_exposure`),dm(n)),p.dispose();let v=n===`room`?null:e.createFramebuffer(),y=v?K(e,19,e.LINEAR_MIPMAP_LINEAR):null,b=v?e.createRenderbuffer():null;if(v&&y&&(e.bindFramebuffer(e.FRAMEBUFFER,v),e.texStorage2D(e.TEXTURE_2D,10,e.RGBA8,768,432),e.framebufferTexture2D(e.FRAMEBUFFER,e.COLOR_ATTACHMENT0,e.TEXTURE_2D,y,0),e.bindRenderbuffer(e.RENDERBUFFER,b),e.renderbufferStorage(e.RENDERBUFFER,e.DEPTH_COMPONENT24,768,432),e.framebufferRenderbuffer(e.FRAMEBUFFER,e.DEPTH_ATTACHMENT,e.RENDERBUFFER,b),e.checkFramebufferStatus(e.FRAMEBUFFER)!==e.FRAMEBUFFER_COMPLETE))throw Error(`floor reflection`);return{id:n,draw:function(t,n,r,i,a,o){e.enable(e.CULL_FACE),e.enable(e.DEPTH_TEST),e.clear(e.COLOR_BUFFER_BIT),e.bindVertexArray(s),m.use(),lm(e,m,t,r),e.uniformMatrix4fv(m.at(`u_vp`),!1,n),e.uniform3fv(m.at(`u_drone`),t.drone),e.uniform2f(m.at(`u_size`),a,o),e.uniform1i(m.at(`u_return`),14),v&&y&&(e.bindFramebuffer(e.FRAMEBUFFER,v),e.viewport(0,0,768,432),e.clear(e.COLOR_BUFFER_BIT|e.DEPTH_BUFFER_BIT),e.frontFace(e.CW),e.uniform1i(m.at(`u_mirror`),1),e.uniform3f(m.at(`u_eye`),t.at[0],t.at[1],-t.at[2]),e.drawElements(e.TRIANGLES,_,e.UNSIGNED_SHORT,0),e.frontFace(e.CCW),e.bindFramebuffer(e.FRAMEBUFFER,i),e.viewport(0,0,a,o),e.activeTexture(e.TEXTURE0+19),e.bindTexture(e.TEXTURE_2D,y),e.generateMipmap(e.TEXTURE_2D),e.uniform1i(m.at(`u_mirror`),0),e.uniform1i(m.at(`u_return`),19)),e.uniform3fv(m.at(`u_eye`),t.at),e.drawElements(e.TRIANGLES,_,e.UNSIGNED_SHORT,0),e.disable(e.CULL_FACE),e.bindVertexArray(null)},dispose:()=>{e.deleteBuffer(c),e.deleteBuffer(l),e.deleteVertexArray(s),e.deleteFramebuffer(v),e.deleteRenderbuffer(b);for(let t of[y,u,d])e.deleteTexture(t);m.dispose()}}}function th({trees:e,photos:t,grid:n}){let r=[];e.forEach(({stand:e},t)=>{for(let n=0;n<e.length;n+=8){let i=Array.from(e.subarray(n,n+8));i[5]=t,r.push(...i)}});let[i,a]=t;if(i&&a){let{width:e,height:t}=a.image,o=new OffscreenCanvas(e,t).getContext(`2d`,{willReadFrequently:!0});if(!o)throw Error(`canvas`);o.drawImage(a.image,0,0);let[s=0,c=0,l=1,u=1]=i.xform,d={west:-s/l,east:(1-s)/l,south:(c-1)/u,north:c/u},f=ro(o.getImageData(0,0,e,t).data,e,t,a.xform,d);for(let e=0;e<f.length;e+=4){let[t=0,i=0,a=0,o=0]=f.subarray(e,e+4),s=a<2?2:+(a>2.4&&o<.05),c=[1.7*a,3.1*a,1.05*a][s];r.push(t,i,k(n,t,i),c*(.88+.24*(o*97%1)),a,4+s,0,o)}}return new Float32Array(r)}function nh(e,t,n){let r=G(e,na.portrait),i=G(e,na.far),[a,o]=[256,4],s=e.createFramebuffer();e.bindFramebuffer(e.FRAMEBUFFER,s);for(let t of[0,1]){let r=K(e,15+t,e.LINEAR_MIPMAP_LINEAR);e.texStorage2D(e.TEXTURE_2D,6,e.RGBA8,a*o,a*n.length),e.framebufferTexture2D(e.FRAMEBUFFER,e.COLOR_ATTACHMENT0+t,e.TEXTURE_2D,r,0)}let c=e.createRenderbuffer();if(e.bindRenderbuffer(e.RENDERBUFFER,c),e.renderbufferStorage(e.RENDERBUFFER,e.DEPTH_COMPONENT24,a*o,a*n.length),e.framebufferRenderbuffer(e.FRAMEBUFFER,e.DEPTH_ATTACHMENT,e.RENDERBUFFER,c),e.drawBuffers([e.COLOR_ATTACHMENT0,e.COLOR_ATTACHMENT1]),e.checkFramebufferStatus(e.FRAMEBUFFER)!==e.FRAMEBUFFER_COMPLETE)throw Error(`framebuffer`);e.viewport(0,0,a*o,a*n.length),e.enable(e.DEPTH_TEST),e.clear(e.COLOR_BUFFER_BIT|e.DEPTH_BUFFER_BIT),r.use(),e.uniform1i(r.at(`u_bark`),18),e.uniform1i(r.at(`u_leaves`),11),n.forEach(({crown:t,meshes:[n]},i)=>{let o=nm[i];if(!n||!o)return;let[s,c]=[[6,3.4],[11,3.6],[1.9,1.7]][i];e.uniform2fv(r.at(`u_crown`),t),e.uniform3fv(r.at(`u_heart`),o.heart),e.uniform2iv(r.at(`u_sheet`),o.sheet);let[l,u]=[1/(ln[0]*c),1/(ln[1]*s)];e.uniformMatrix4fv(r.at(`u_vp`),!1,[l,0,0,0,0,0,.5/c,0,0,u,0,0,0,-.5*s*u,0,1]),e.bindVertexArray(n.vao),e.bindBuffer(e.ARRAY_BUFFER,n.places);for(let[t,r]of[2,8,14,21].entries()){let o=(.5+r)/25.71,l=[0,0,0,s,c,c*.067,t*1.7,o];e.bufferSubData(e.ARRAY_BUFFER,0,new Float32Array(l)),e.viewport(t*a,i*a,a,a),e.drawElementsInstanced(e.TRIANGLES,n.count,e.UNSIGNED_INT,0,1)}}),e.deleteFramebuffer(s),e.deleteRenderbuffer(c);for(let t of[0,1])e.activeTexture(e.TEXTURE0+15+t),e.generateMipmap(e.TEXTURE_2D);let l=e.createVertexArray();return e.bindVertexArray(l),q(e,e.ARRAY_BUFFER,t),J(e,0,4,32,0,1),J(e,1,4,32,16,1),e.bindVertexArray(null),{far:i,draw(){e.uniform1i(i.at(`u_tint`),15),e.uniform1i(i.at(`u_face`),16),e.uniform2fv(i.at(`u_swap`),le),e.bindVertexArray(l),e.drawArraysInstanced(e.TRIANGLE_STRIP,0,4,t.length/8)}}}function rh(e,t){let n=th(t),r=om[t.site],i=G(e,er(na.sky,r)),a=G(e,er(na.terrain,r)),o=G(e,na.tree),s=G(e,na.shadow),c=G(e,na.grass),l=G(e,na.walker),u=e.createVertexArray(),{grid:m,sun:h}=t,_=ne(h,up),y=ne(h,dp),b=v(t.trees,up,tm);if(K(e,0,e.NEAREST),e.pixelStorei(e.UNPACK_ALIGNMENT,1),e.texImage2D(e.TEXTURE_2D,0,e.R32F,m.nx,m.ny,0,e.RED,e.FLOAT,m.heights),t.surface.length){if(t.surface.length!==4*m.nx*m.ny)throw Error(`landscape surface`);K(e,1,e.LINEAR_MIPMAP_LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,m.nx,m.ny,0,e.RGBA,e.UNSIGNED_BYTE,t.surface),e.generateMipmap(e.TEXTURE_2D)}let D=e.getExtension(`EXT_texture_filter_anisotropic`);t.photos.forEach((t,n)=>{K(e,1+n,e.LINEAR_MIPMAP_LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,e.RGBA,e.UNSIGNED_BYTE,t.image),t.image.close(),e.generateMipmap(e.TEXTURE_2D),D&&e.texParameterf(e.TEXTURE_2D,D.TEXTURE_MAX_ANISOTROPY_EXT,8)});let ee=(t,n)=>{let r=K(e,t,e.LINEAR);return e.texStorage2D(e.TEXTURE_2D,1,e.DEPTH_COMPONENT24,n,n),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_COMPARE_MODE,e.COMPARE_REF_TO_TEXTURE),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_COMPARE_FUNC,e.LEQUAL),r},te=ee(4,lp);K(e,5,e.LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.RG8,tm,tm,0,e.RG,e.UNSIGNED_BYTE,b);let re=ee(6,em);K(e,7,e.LINEAR_MIPMAP_LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,512,512,0,e.RGBA,e.UNSIGNED_BYTE,g()),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_S,e.REPEAT),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_T,e.REPEAT),e.generateMipmap(e.TEXTURE_2D);let O=()=>{e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_S,e.REPEAT),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_T,e.REPEAT),e.generateMipmap(e.TEXTURE_2D),D&&e.texParameterf(e.TEXTURE_2D,D.TEXTURE_MAX_ANISOTROPY_EXT,8)},oe=C();K(e,12,e.LINEAR_MIPMAP_LINEAR);let se=Math.sqrt(oe.length/4);e.texImage2D(e.TEXTURE_2D,0,e.SRGB8_ALPHA8,se,se,0,e.RGBA,e.UNSIGNED_BYTE,oe),O();let ce=cm(oe);K(e,13,e.LINEAR_MIPMAP_LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,512,512,0,e.RGBA,e.UNSIGNED_BYTE,p()),O(),K(e,18,e.LINEAR_MIPMAP_LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.R8,512,512,0,e.RED,e.UNSIGNED_BYTE,d()),O(),K(e,14,e.LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,e.RGBA,e.UNSIGNED_BYTE,t.sky),e.texParameteri(e.TEXTURE_2D,e.TEXTURE_WRAP_S,e.REPEAT),t.sky.close(),K(e,8,e.LINEAR_MIPMAP_LINEAR),e.pixelStorei(e.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!0),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,e.RGBA,e.UNSIGNED_BYTE,f()),e.generateMipmap(e.TEXTURE_2D),K(e,11,e.LINEAR_MIPMAP_LINEAR),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,e.RGBA,e.UNSIGNED_BYTE,x()),e.pixelStorei(e.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!1),e.generateMipmap(e.TEXTURE_2D),D&&e.texParameterf(e.TEXTURE_2D,D.TEXTURE_MAX_ANISOTROPY_EXT,4);let A=t.rings.map((n,i)=>{let a=e.createVertexArray();e.bindVertexArray(a);let o=!i&&n.step===3&&m.cell===5;q(e,e.ARRAY_BUFFER,o?n.verts.map(w):n.verts),J(e,0,2,8,0),q(e,e.ELEMENT_ARRAY_BUFFER,n.indices);let s=r&&t.rings.length===1,c=s?ue(m,-2*n.verts[0]):null,l=s?q(e,e.ARRAY_BUFFER,0,e.DYNAMIC_DRAW):null;return s&&J(e,1,2,8,0,1),{vao:a,tiles:c,origins:l,count:n.indices.length,step:o?m.cell:n.step}}),de=t.trees.map(({crown:n,stand:r},i)=>({crown:n,stand:r,lists:[new Float32Array(r.length),new Float32Array(r.length)],meshes:[!0,!1].map(n=>{let{verts:a,indices:o}=S(i,n,t.site===`alba`&&i===1),s=e.createVertexArray();e.bindVertexArray(s),q(e,e.ARRAY_BUFFER,a),J(e,0,3,32,0),J(e,1,3,32,12),J(e,2,2,32,24),q(e,e.ELEMENT_ARRAY_BUFFER,o);let c=q(e,e.ARRAY_BUFFER,Math.max(32,r.byteLength),e.DYNAMIC_DRAW);return J(e,3,4,32,0,1),J(e,4,4,32,16,1),{vao:s,count:o.length,places:c}})})),et=nh(e,n,de),tt={vao:e.createVertexArray(),count:0,verts:null,index:null};e.bindVertexArray(tt.vao),tt.verts=q(e,e.ARRAY_BUFFER,ao*24,e.DYNAMIC_DRAW),J(e,0,3,24,0),J(e,1,3,24,12),tt.index=q(e,e.ELEMENT_ARRAY_BUFFER,ao*12,e.DYNAMIC_DRAW);let nt=e.createVertexArray();e.bindVertexArray(nt);let j=[0,4,8].flatMap(e=>[0,1,2,2,1,3].map(t=>e+t));q(e,e.ELEMENT_ARRAY_BUFFER,new Uint16Array(j)),e.bindVertexArray(null);let it=e.createFramebuffer();e.bindFramebuffer(e.FRAMEBUFFER,it),e.drawBuffers([e.NONE]),e.readBuffer(e.NONE),e.enable(e.DEPTH_TEST),s.use();for(let[t,n,r]of[[te,_,lp],[re,y,em]]){e.framebufferTexture2D(e.FRAMEBUFFER,e.DEPTH_ATTACHMENT,e.TEXTURE_2D,t,0),e.viewport(0,0,r,r),e.clear(e.DEPTH_BUFFER_BIT),e.uniformMatrix4fv(s.at(`u_vp`),!1,n);for(let n of de){let r=n.meshes[0];if(!r)continue;e.uniform2fv(s.at(`u_crown`),n.crown),e.bindVertexArray(r.vao),e.bindBuffer(e.ARRAY_BUFFER,r.places);let[i,a]=n.lists;if(!i||!a)continue;let o=t===re?ie(n.stand,[0,0,0],i,a)[0]:n.stand.length/8;o&&(e.bufferSubData(e.ARRAY_BUFFER,0,t===re?i:n.stand,0,o*8),e.drawElementsInstanced(e.TRIANGLES,r.count,e.UNSIGNED_INT,0,o))}}e.deleteFramebuffer(it);let M=G(e,na.lens),at=Math.min(4,e.getParameter(e.MAX_SAMPLES)),ot=t=>Array.from(e.getInternalformatParameter(e.RENDERBUFFER,t,e.SAMPLES)),st=[e.RGBA8,e.DEPTH_COMPONENT24].every(e=>ot(e).includes(2)),[ct,lt,ut]=[e.createFramebuffer(),e.createFramebuffer(),e.createFramebuffer()],dt=e.createRenderbuffer(),en=e.createRenderbuffer(),N=e.createRenderbuffer(),tn=K(e,17,e.LINEAR);function nn(t,n){e.bindFramebuffer(e.FRAMEBUFFER,t);for(let[t,r,i,a,o,s]of n)e.bindRenderbuffer(e.RENDERBUFFER,r),e.renderbufferStorageMultisample(e.RENDERBUFFER,s,i,a,o),e.framebufferRenderbuffer(e.FRAMEBUFFER,t,e.RENDERBUFFER,r);if(e.checkFramebufferStatus(e.FRAMEBUFFER)!==e.FRAMEBUFFER_COMPLETE)throw Error(`framebuffer`)}nn(ut,[[e.COLOR_ATTACHMENT0,N,e.RGBA8,sp[0],sp[1],0]]);let rn=[0,0];function an(t,n){if(rn[0]===t&&rn[1]===n)return;rn=[t,n];let r=st&&t*n>3686400?2:at;nn(ct,[[e.COLOR_ATTACHMENT0,dt,e.RGBA8,t,n,r],[e.DEPTH_ATTACHMENT,en,e.DEPTH_COMPONENT24,t,n,r]]),e.activeTexture(e.TEXTURE0+17),e.texImage2D(e.TEXTURE_2D,0,e.RGBA8,t,n,0,e.RGBA,e.UNSIGNED_BYTE,null),e.bindFramebuffer(e.FRAMEBUFFER,lt),e.framebufferTexture2D(e.FRAMEBUFFER,e.COLOR_ATTACHMENT0,e.TEXTURE_2D,tn,0)}function on(t,n,r){e.bindFramebuffer(e.FRAMEBUFFER,t),e.viewport(0,0,n,r),e.disable(e.DEPTH_TEST),e.disable(e.CULL_FACE),M.use(),e.uniform4f(M.at(`u_lens`),sn[0],sn[1],sn[2],t?-1:1),e.bindVertexArray(u),e.drawArrays(e.TRIANGLES,0,3)}let sn=[1,1,0],cn;function ln(t,n,r,{bend:i,chip:a}){sn=[n,r,i];let{f:o,r:s,u:c}=t,l=cn??t,u=(t.time??0)-(l.time??0),d=[t.at[0]-l.at[0],t.at[1]-l.at[1],t.at[2]-l.at[2]],f=u>0&&u<.1&&l.epoch===t.epoch&&!l.observer&&!t.observer&&l.workshop===t.workshop&&l.interior===t.interior&&l.site===t.site&&l.tan===t.tan&&Math.hypot(...d)<.2+32*u;M.use(),e.uniform1i(M.at(`u_picture`),17),e.uniform3f(M.at(`u_shift`),T(l.r,d),T(l.u,d),T(l.f,d)),e.uniform1f(M.at(`u_time`),t.time??0),e.uniform4fv(M.at(`u_chip`),a),e.uniform1f(M.at(`u_shutter`),f?Math.min(1,im/u):0),e.uniformMatrix3fv(M.at(`u_was`),!1,[s,c,o].flatMap(e=>[T(l.r,e),T(l.u,e),T(l.f,e)])),e.uniform3f(M.at(`u_sun`),T(h,s),T(h,c),t.workshop||t.sky===`front`||t.sky===`rain`?0:T(h,o)),cn=t}let dn=[[0,0,ae[0],ae[1]],[ae[0],ae[1],le[0],le[1]]],P=1,F;function tr(e){let[t,n,r]=e.at,i=Math.floor(((t+e.f[0]*1.5)/(2*up)+.5)*tm),a=Math.floor(((n+e.f[1]*1.5)/(2*up)+.5)*tm),o=i>=0&&i<tm&&a>=0&&a<tm?(b[(i+a*tm)*2]??0)/255:0,s=r-k(m,t,n),c=o*Math.max(0,Math.min(1,(8-s)/4)),l=(e.sky===`front`?1.17:1.02)+.41*c-.24*Math.max(0,e.f[2]),u=(e.time??0)-(F?.time??0);return!F||e.epoch!==F.epoch||e.sky!==F.sky||e.workshop!==F.workshop||!!e.observer!=!!F.observer||u<0?P=l:P+=(l-P)*(1-Math.exp(-u/(l<P?.22:.54))),F=e,s}let I,L,nr,rr=rt(m,t.workshop);function ir(n,s,d,f,p){let g=tr(n),v=n.time??0,b=t=>{t.use(),e.uniform1f(t.at(`u_exposure`),P),sm(e,t,n),e.uniform1f(t.at(`u_windTime`),v),e.uniform1i(t.at(`u_wind`),+!!n.wind),e.uniform1i(t.at(`u_site`),r),e.uniform3fv(t.at(`u_sun`),h),e.uniform3fv(t.at(`u_eye`),n.at),e.uniformMatrix4fv(t.at(`u_vp`),!1,s),e.uniformMatrix4fv(t.at(`u_light`),!1,_),e.uniformMatrix4fv(t.at(`u_focus`),!1,y),e.uniform1i(t.at(`u_shadow`),4),e.uniform1i(t.at(`u_canopy`),5),e.uniform1i(t.at(`u_close`),6),e.uniform1i(t.at(`u_detail`),7),e.uniform1i(t.at(`u_sprays`),8),e.uniform1i(t.at(`u_leaves`),11),e.uniform1i(t.at(`u_bark`),18),e.uniform3fv(t.at(`u_drone`),n.drone)};e.enable(e.DEPTH_TEST);let x=n=>{b(n),e.uniform4f(n.at(`u_grid`),m.west,m.south,m.cell,0),e.uniform1i(n.at(`u_heights`),0),e.uniform3fv(n.at(`u_mean`),t.mean),t.surface.length&&e.uniform1i(n.at(`u_ortho0`),1),t.photos.forEach((t,r)=>{e.uniform1i(n.at(`u_ortho${r}`),1+r),e.uniform4fv(n.at(`u_xform[${r}]`),t.xform),e.uniform2fv(n.at(`u_edge[${r}]`),t.edge)})};x(a),e.uniform1i(a.at(`u_meadow`),12),e.uniform1i(a.at(`u_relief`),13),e.uniform4fv(a.at(`u_straw`),ce),lm(e,a,n,p),e.uniform3f(a.at(`u_walker`),f?.[0]??0,f?.[1]??0,+!!f),e.enable(e.CULL_FACE),A.forEach((t,r)=>{if(t.tiles){let r=t.tiles(s,n.at);e.bindVertexArray(t.vao),e.bindBuffer(e.ARRAY_BUFFER,t.origins),e.bufferData(e.ARRAY_BUFFER,r,e.DYNAMIC_DRAW),e.drawElementsInstanced(e.TRIANGLES,t.count,e.UNSIGNED_INT,0,r.length/2)}else r&&e.enable(e.POLYGON_OFFSET_FILL),e.polygonOffset(r,1.5*r),e.uniform2f(a.at(`u_origin`),Math.round(n.at[0]/t.step)*t.step,Math.round(n.at[1]/t.step)*t.step),e.bindVertexArray(t.vao),e.drawElements(e.TRIANGLES,t.count,e.UNSIGNED_INT,0)}),e.disable(e.POLYGON_OFFSET_FILL),e.disable(e.CULL_FACE),e.depthFunc(e.EQUAL),b(i),e.uniform1i(i.at(`u_dome`),14),e.uniform3fv(i.at(`u_f`),n.f),e.uniform3f(i.at(`u_r`),n.r[0]*n.tan,n.r[1]*n.tan,n.r[2]*n.tan);let S=n.tan/d;if(e.uniform3f(i.at(`u_u`),n.u[0]*S,n.u[1]*S,n.u[2]*S),e.bindVertexArray(u),e.drawArrays(e.TRIANGLES,0,3),e.depthFunc(e.LESS),e.enable(e.SAMPLE_ALPHA_TO_COVERAGE),e.colorMask(!0,!0,!0,!1),b(o),de.forEach((t,r)=>{let[i,a]=t.lists,s=nm[r];if(!i||!a||!s)return;let c=ie(t.stand,n.at,i,a,n,d);e.uniform2fv(o.at(`u_crown`),t.crown),e.uniform3fv(o.at(`u_heart`),s.heart),e.uniform2iv(o.at(`u_sheet`),s.sheet),t.meshes.forEach((n,r)=>{let i=c[r],a=t.lists[r],s=dn[r];i&&a&&s&&(e.uniform4fv(o.at(`u_fade`),s),e.bindVertexArray(n.vao),e.bindBuffer(e.ARRAY_BUFFER,n.places),e.bufferSubData(e.ARRAY_BUFFER,0,a,0,i*8),e.drawElementsInstanced(e.TRIANGLES,n.count,e.UNSIGNED_INT,0,i))})}),b(et.far),et.draw(),e.colorMask(!0,!0,!0,!0),e.disable(e.SAMPLE_ALPHA_TO_COVERAGE),f){let t=od(f,m,h);b(l),e.bindVertexArray(tt.vao),e.bindBuffer(e.ARRAY_BUFFER,tt.verts),e.bufferSubData(e.ARRAY_BUFFER,0,t.vertices),e.bufferSubData(e.ELEMENT_ARRAY_BUFFER,0,t.indices),e.drawElements(e.TRIANGLES,t.indices.length,e.UNSIGNED_SHORT,0)}if(g<25){e.enable(e.SAMPLE_ALPHA_TO_COVERAGE),e.colorMask(!0,!0,!0,!1),x(c),e.bindVertexArray(nt);for(let t of[un,un*.44]){let r=am*t*.5;if(g>r+1)continue;let i=e=>Math.round((n.at[e]+n.f[e]*r*.4)/t)*t;e.uniform2f(c.at(`u_origin`),i(0),i(1)),e.uniform1f(c.at(`u_step`),t),e.uniform1i(c.at(`u_side`),am),e.drawElementsInstanced(e.TRIANGLES,j.length,e.UNSIGNED_SHORT,0,8100)}e.colorMask(!0,!0,!0,!0),e.disable(e.SAMPLE_ALPHA_TO_COVERAGE)}e.bindVertexArray(null)}let ar=new Uint8Array(cp+sp[0]*sp[1]*4);ar[0]=2;let or=e.createBuffer(),sr=null,cr=e.getExtension(`WEBGL_debug_renderer_info`);return{draw:function(n,i,a,o){an(i,a);let s=i/a;if(n.workshop&&L?.id!==(n.interior??`room`)){let r=n.interior??`room`;L?.dispose(),L=eh(e,t,r),rr=rt(m,t.interiors?.[r]??t.workshop)}let c=rr(n,s),l=rm[c?`eye`:n.whoop?`whoop`:`neo`],d=(1+l.bend*(1+1/(s*s)))/(1+l.bend),f=c?.view??n,p={...f,tan:f.tan*d},h=E(p,s,p.workshop);if(e.bindFramebuffer(e.FRAMEBUFFER,ct),e.viewport(0,0,i,a),e.depthMask(!0),e.clear(e.DEPTH_BUFFER_BIT),p.workshop&&L?(L.draw(p,h,c,ct,i,a),F=void 0):ir(p,h,s,o,c),c&&(nr??=um(e,t,_,y),nr(c,h,P)),p.sky===`rain`&&r&&!p.workshop){(I??=G(e,na.rain)).use(),sm(e,I,p),e.uniformMatrix4fv(I.at(`u_vp`),!1,h),e.uniform1i(I.at(`u_wind`),+!!p.wind),e.uniform3fv(I.at(`u_air`),p.air??(p.wind?[2.82,1.03,0]:[0,0,0])),e.uniform1f(I.at(`u_pixel`),2*p.tan/i);let t=(p.time??0)-(cn?.time??0),n=cn,r=n&&n.epoch===p.epoch&&t>0&&t<.15&&!!n.observer==!!p.observer?p.at.map((e,r)=>Math.min(20,Math.max(-20,(e-(n.at[r]??e))/t))):[0,0,0];e.uniform3fv(I.at(`u_velocity`),r),e.bindVertexArray(u),e.enable(e.DEPTH_TEST),e.disable(e.CULL_FACE),e.depthMask(!1),e.enable(e.BLEND),e.blendFuncSeparate(e.SRC_ALPHA,e.ONE_MINUS_SRC_ALPHA,e.ZERO,e.ONE),e.drawArraysInstanced(e.TRIANGLE_STRIP,0,4,12500),e.disable(e.BLEND),e.depthMask(!0),e.bindVertexArray(null)}e.bindFramebuffer(e.READ_FRAMEBUFFER,ct),e.bindFramebuffer(e.DRAW_FRAMEBUFFER,lt),e.blitFramebuffer(0,0,i,a,0,0,i,a,e.COLOR_BUFFER_BIT,e.NEAREST),ln(p,p.tan,s,l),on(null,i,a)},capture:function(t){if(sr)return!1;let[n,r]=sp;on(ut,n,r),e.bindFramebuffer(e.READ_FRAMEBUFFER,ut),e.bindBuffer(e.PIXEL_PACK_BUFFER,or),e.bufferData(e.PIXEL_PACK_BUFFER,n*r*4,e.STREAM_READ),e.readPixels(0,0,n,r,e.RGBA,e.UNSIGNED_BYTE,0),e.bindBuffer(e.PIXEL_PACK_BUFFER,null);let i=e.fenceSync(e.SYNC_GPU_COMMANDS_COMPLETE,0);return i&&(sr={sync:i,at:t}),e.flush(),!0},collect:function(t){if(!sr)return null;let n=e.clientWaitSync(sr.sync,0,0);if(n===e.TIMEOUT_EXPIRED)return null;let{sync:r,at:i}=sr;return sr=null,e.deleteSync(r),n===e.WAIT_FAILED?null:(e.bindBuffer(e.PIXEL_PACK_BUFFER,or),e.getBufferSubData(e.PIXEL_PACK_BUFFER,0,ar,cp),e.bindBuffer(e.PIXEL_PACK_BUFFER,null),new DataView(ar.buffer).setUint32(4,Math.max(0,Math.round(t-i)),!0),ar)},discard:function(){sr&&e.deleteSync(sr.sync),sr=null},card:String(e.getParameter(cr?cr.UNMASKED_RENDERER_WEBGL:e.RENDERER))}}var ih=new URL(new URL(`sky.webp`,import.meta.url).href,``+import.meta.url).href;function ah(e){let t=new DataView(e).getUint32(0,!0),n=JSON.parse(new TextDecoder().decode(new Uint8Array(e,4,t))),r=4+t,i=({at:t,len:n})=>new Float32Array(e,r+t,n),a=({at:t,len:n})=>new Uint32Array(e,r+t,n);return{site:n.site??`woods`,surface:n.surface?new Uint8Array(e,r+n.surface.at,n.surface.len*4):new Uint8Array,grid:{...n.grid,heights:i(n.grid.heights)},rings:n.rings.map(e=>({step:e.step,verts:i(e.verts),indices:a(e.indices)})),trees:n.trees.map(e=>({crown:e.crown,stand:i(e.stand)})),ortho:n.ortho,mean:n.mean,sun:n.sun,interiors:n.interiors,workshop:n.workshop??[]}}async function oh(e,t=`woods`){let n=async e=>{let t=await fetch(e);if(!t.ok)throw Error(`${e}: ${t.status}`);return t},r=n=>new URL(`scene/${e}/${t===`woods`?``:`${t}/`}${n}`,document.baseURI),i=async e=>createImageBitmap(await(await n(e)).blob()),{ortho:a,...o}=ah(await(await n(r(`scene.bin`))).arrayBuffer());if(o.site!==t)throw Error(`scene identity`);let[s,...c]=await Promise.all([i(ih),...a.map(async({xform:e,fade:t},n)=>({image:await i(r(`ortho${n}.jpg`)),xform:e,edge:t}))]);return{...o,photos:c,sky:s}}var sh=250,ch=1e4,lh=1e3/30,uh=3e4,dh=`released`;function eg(){let e=document.createElement(`canvas`);return e.className=`invisible block h-full w-full`,e.setAttribute(`aria-hidden`,`true`),e.addEventListener(`webglcontextlost`,t=>{e===Y&&(t.preventDefault(),Z!==dh&&a1(`context lost`,!1))}),e.addEventListener(`webglcontextrestored`,()=>{e===Y&&(Z=``)}),e}var Y=eg(),tg,X=null,ng=null,Z=``,rg=!1,Q=[],$=null,ig=0,ag=0,og=null,sg=null,cg=[0,0],lg=null,ug=0,dg=0,e_=0,t_=4,n_=!1,r_=0,i_=0,a_=[],o_=0,s_=oe(),c_=1,l_=re();n(`pose`).subscribe(e=>l_.hear(e,performance.now()));var u_=new TextEncoder;function d_(e){if($&&(!Q.length||!n(`scene`).peek()))return;let t=u_.encode(JSON.stringify(e)),i=new Uint8Array(t.length+1);i[0]=1,i.set(t,1),r(i)}function e1(){X?.discard(),sg=null,$&&($.drawn=null),dg=e_=i_=r_=ug=o_=0,n_=!1,a_=[]}function t1(e){e||(ce.value=null),$||Y.classList.toggle(`invisible`,!e);for(let{copy:t}of Q)t.classList.toggle(`invisible`,!e)}function n1(e,t){(Y.width!==e||Y.height!==t)&&(Y.width=e,Y.height=t)}var r1=(e,t,n)=>e-t<(Math.round(n/t_)-.5)*t_;function i1(){for(let{box:e,copy:t}of Q){if(!t.isConnected)continue;let[n,r]=D(e.clientWidth,e.clientHeight,devicePixelRatio,1);(t.width!==n||t.height!==r)&&(t.width=n,t.height=r),t.getContext(`2d`,{alpha:!1})?.drawImage(Y,0,0,n,r)}}function a1(e,t=!0){Z=String(e instanceof Error?e.message:e).slice(0,200),e1(),X=null,t1(!1),d_({state:`off`,why:Z}),console.warn(`world`,Z),t&&setTimeout(()=>{Z=``},ch)}async function o1(e){rg=!0,d_({state:`loading`});try{if(!(ng??=Y.getContext(`webgl2`,{alpha:!1,antialias:!1,depth:!1,powerPreference:`high-performance`})))throw Error(`WebGL 2`);let t=await oh(e.version,e.site);if(!(Q.length||$)||document.hidden||ng.isContextLost()||(n(`scene`).peek()??$?.offline)?.site!==e.site){for(let e of[t.sky,...t.photos.map(e=>e.image)])e.close();if(ng.isContextLost())throw Error(`context lost`);return}X=rh(ng,t),tg=e.site,e1()}catch(e){a1(e)}finally{rg=!1}}function s1(){(Q.length||$)&&(document.hidden?(ig&&cancelAnimationFrame(ig),ig=0,e1(),d_({state:`off`,why:`hidden`})):ig||=(d_({state:`loading`}),requestAnimationFrame(c1)))}document.addEventListener(`visibilitychange`,s1);function c1(e){if(document.hidden||!(Q.length||$))return;ig=requestAnimationFrame(c1);let t=n(`scene`).peek(),r=t??$?.offline;$&&(!r||r.readback||$.offline&&$.offline.site!==r.site||Z&&Z!==dh)&&a0($),r&&X&&r.site!==tg&&($?.drawn&&!$.offline&&a0($),function(){e1(),t1(!1),X=lg=og=null;let e=Y;Y=eg(),e.replaceWith(Y),ng?.getExtension(`WEBGL_lose_context`)?.loseContext(),ng=null,c_=1,s_=oe()}()),Q.length&&l1(e,t),$&&r&&u1($,e,r)}function l1(e,t){if(!t){og&&e1(),lg=og=null,t1(!1);return}if(!X){!rg&&!Z&&o1(t),e-e_>=sh&&(e_=e,d_(Z?{state:`off`,why:Z}:{state:`loading`}));return}let n=l_.at(e);if(!n||n.site!==t.site)return;let i=se(t.readback&&n.observer?{...n,observer:null}:n,t.site);if(og&&(og.epoch!==i.epoch||og.workshop!==i.workshop||og.interior!==i.interior||!!og.observer!=!!i.observer)&&(e1(),lg=null),og=i,t.readback){let e=X.collect(performance.now());e&&r(e)}else dg&&=(X.discard(),0);let a=e-r_;r_=e,a>0&&a<100&&(!n_||a<t_*.75)&&(t_+=(a-t_)/20),n_=!1;let o=i.gesture!=null&&i.gesture!==lg;if(!o&&i_&&r1(e,i_,t.rest))return;i_=e;let s=Q.at(-1)?.box;if(!s?.clientWidth||!s.clientHeight)return;let c=t.readback?Math.max(1,sp[0]/s.clientWidth/devicePixelRatio):1,[l,u]=D(s.clientWidth*c,s.clientHeight*c,devicePixelRatio,Math.min(t.quality,1)*c_,t.quality===2);(cg[0]!==l||cg[1]!==u)&&(cg=[l,u],sg=null),Y.style.imageRendering=t.fast?`pixelated`:`auto`;let d=!te(sg,i);try{(d||o)&&(n1(l,u),X.draw(i,l,u,i.walker),n_=!0,$&&($.drawn=null),o&&(lg=i.gesture??null,d_({state:`painted`,epoch:i.epoch,seq:i.seq,gesture:lg})),i1(),sg=i,ce.value=i.observer?null:i,t1(!0)),t.readback&&e>=dg-3&&X.capture(e)&&(dg=(e-dg<lh?dg:e)+lh)}catch(e){a1(e);return}if(d?(ug&&e>ug&&(a_.push(Math.round((e-ug)*100)/100),c_=s_(a)),ug=e,o_++):e-ug>=sh&&(ug=0),!e_||e-e_>=sh){let t=e_?o_*1e3/(e-e_):0;e_=e,Y.dataset.fps=t.toFixed(0),Y.dataset.size=`${l}x${u}`,d_({state:`on`,w:l,h:u,fps:t,gpu:X.card,ms:a_,epoch:i.epoch,seq:i.seq,drawn:o_}),a_=[],o_=0}}function u1(e,t,n){if(!X){!rg&&!Z&&o1(n);return}let{box:r}=e;if(r.clientWidth&&r.clientHeight&&!(e.drawn&&r1(t,e.at,n.rest)))try{let i=se(e.view(t),n.site),a=e.offline&&n.quality===2?e.scale(t,i.time,n.rest):c_,[o,s]=D(r.clientWidth,r.clientHeight,devicePixelRatio,Math.min(n.quality,1)*a,n.quality===2);if(te(e.drawn,i)&&Y.width===o&&Y.height===s)return;n1(o,s),Y.style.imageRendering=n.fast?`pixelated`:`auto`,X.draw(i,o,s,i.walker),Y.classList.remove(`invisible`),e.drawn=i,e.at=t,n_=!0}catch(t){console.warn(`replay`,t),a0(e)}}function d1(){for(let{box:e,copy:t}of $?Q:Q.slice(0,-1))e.append(t);let e=Q.at(-1);$?$.box.append(Y):e?(e.copy.remove(),e.box.append(Y)):Y.remove(),sg=null,i_=0}function e0(){let e=ng?.getExtension(`WEBGL_lose_context`);e&&(Z=dh,X=null,t1(!1),e.loseContext(),setTimeout(()=>e.restoreContext(),1e3))}function t0(e){let t=document.createElement(`canvas`);t.className=Y.className,t.setAttribute(`aria-hidden`,`true`);let n={box:e,copy:t};return Q.push(n),clearTimeout(ag),d1(),ig||s1(),()=>{Q.splice(Q.indexOf(n),1),t.remove(),n0()}}function n0(){d1(),Q.length||(e1(),lg=og=null,$||(ig&&cancelAnimationFrame(ig),ig=0,ag=setTimeout(e0,uh)))}function r0(e){let t={...e,drawn:null,at:0,scale:ee()};return $=t,Y.classList.add(`invisible`),clearTimeout(ag),d1(),ig||s1(),()=>i0(t)}function i0(e){$===e&&($=null,Y.classList.add(`invisible`),n0())}function a0(e){i0(e),e.onEnd()}function o0({onShow:n}){let r=e(`scene`);e(`pose`);let i=a(null),s=!!r;return o(()=>{if(s&&i.current)return n(),t0(i.current)},[s]),t(`div`,{ref:i,class:`pointer-events-none absolute inset-0`})}function s0({channel:e,fill:r,creditClass:i=`right-1 bottom-1 max-w-[calc(100%-8px)]`,children:s,class:l}){let d=a(null),f=e===0?n(`picture`).value.credit:``,[p,h]=u(16/9);return o(()=>{if(d.current)return m(d.current,e,(e,t)=>h(e/t))},[e]),t(`div`,{class:c(`@container-size absolute inset-0 overflow-hidden`,l),children:[t(`div`,{class:`absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2`,style:{aspectRatio:p,width:`${r?`max`:`min`}(100cqw, calc(100cqh * ${p}))`},children:[t(`canvas`,{ref:d,class:`block h-full w-full`}),e===0&&t(o0,{onShow:()=>h(16/9)}),s]}),f&&t(`span`,{class:c(`absolute bg-night/70 px-1 text-right text-paper text-xs`,i),title:f,children:[t(`span`,{class:`@max-[200px]:sr-only`,children:f}),t(`span`,{"aria-hidden":`true`,class:`hidden @max-[200px]:inline`,children:[t(`span`,{class:`@max-[128px]:hidden`,children:`CC-BY 4.0 `}),`scne.es`]})]})]})}function c0({boxes:e}){return t(s,{children:e.map(e=>t(`div`,{class:c(`absolute border-2 border-current shadow-[0_0_0_1px_rgb(0_0_0/.5)]`,i[e.tone]),style:{left:`${e.x*100}%`,top:`${e.y*100}%`,width:`${e.w*100}%`,height:`${e.h*100}%`},children:t(`span`,{class:c(`absolute left-[-2px] whitespace-nowrap px-1.5 font-semibold text-ink text-xs`,l[e.tone],e.y>.05?`bottom-full`:`top-0`),children:e.label})},`${e.label}${e.x}${e.y}`))})}function l0({x:e,y:n,label:r,tone:a,ring:o}){return t(`div`,{class:c(`absolute inset-0`,i[a]),children:[o&&t(`svg`,{class:`absolute inset-0 h-full w-full`,viewBox:`0 0 1 1`,preserveAspectRatio:`none`,"aria-hidden":`true`,children:t(`polygon`,{points:o.map(e=>e.join()).join(` `),fill:`none`,stroke:`currentColor`,"stroke-width":`2`,"stroke-dasharray":`6 5`,"vector-effect":`non-scaling-stroke`})}),e>=0&&e<=1&&n>=0&&n<=1&&t(`span`,{class:`absolute grid -translate-x-1/2 -translate-y-full justify-items-center gap-1 pb-1`,style:{left:`${e*100}%`,top:`${n*100}%`},children:[t(`span`,{class:`on-video whitespace-nowrap font-medium text-sm`,children:r}),t(`span`,{class:`size-2 rotate-45 bg-current`})]})]})}function u0({children:e,creditClass:r}){let i=n(`picture`).value,a=n(`boxes`).value,o=n(`aim`).value;return t(s0,{channel:0,fill:i.fill,creditClass:r,class:c(!i.live&&`[&_canvas]:opacity-35`),children:[e,o&&t(l0,{...o}),t(c0,{boxes:a})]})}export{r0 as i,u0 as n,s0 as r,c0 as t};