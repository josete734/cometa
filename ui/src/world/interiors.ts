// Surface finishes for the solids defined in core/interiors.rs. All distances,
// including the widths of seams, light spills and paint, are in metres.
export const INTERIOR = `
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
`
