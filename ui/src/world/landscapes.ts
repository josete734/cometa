// The cloud decks, stone and wave trains are parametrized in world metres.
// Sun visibility and erosion are sampled on the same grid as the physics.
export const WEATHER = `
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
`

export const GEOLOGY = `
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
`

export const SURFACE = `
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
`
