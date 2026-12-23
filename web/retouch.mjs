// Two separable RGBA8 passes. Match the editor's CPU rounding between passes.
const vertex = `#version 300 es
void main(){
  vec2 p=vec2((gl_VertexID<<1)&2, gl_VertexID&2);
  gl_Position=vec4(p*2.-1.,0.,1.);
}`;
const fragment = `#version 300 es
precision highp float;
precision highp int;
uniform highp sampler2D src, tmp;
uniform ivec2 extent, origin;
uniform int radius, pass;
uniform vec4 ellipse;
uniform vec3 controls;
out vec4 color;
void main(){
  ivec2 pos=ivec2(gl_FragCoord.xy);
  vec4 raw=texelFetch(src,pos,0);
  vec2 d=(gl_FragCoord.xy+vec2(origin)-ellipse.xy)/ellipse.zw;
  if(pass==1 && (float(pos.x+origin.x)<controls.z || dot(d,d)>1.)){
    color=raw; return;
  }
  vec3 sum=vec3(0.);
  for(int i=-radius;i<=radius;i++){
    ivec2 q=clamp(pos+(pass==0?ivec2(i,0):ivec2(0,i)),ivec2(0),extent-1);
    sum+=(pass==0?texelFetch(src,q,0):texelFetch(tmp,q,0)).rgb;
  }
  vec3 blur=floor(sum*255./float(2*radius+1)+.5);
  if(pass==0){color=vec4(blur/255.,raw.a);return;}
  vec3 rgb=floor(raw.rgb*255.+.5);
  vec3 delta=blur-rgb;
  float diff=dot(abs(delta),vec3(1.));
  vec3 y=vec3(.299,.587,.114);
  ivec3 c=ivec3(rgb);
  int cb=-168736*c.r-331264*c.g+500000*c.b;
  int cr=500000*c.r-418688*c.g-81312*c.b;
  int luma=299*c.r+587*c.g+114*c.b;
  if(diff<72. && luma>55000 && cb>=-51000000 && cb<=-1000000 && cr>=5000000 && cr<=45000000){
    float k=1.-diff/72.;
    rgb+=controls.x*.85*k*k*(delta*.55+vec3(dot(delta,y)*.45));
  }
  rgb+=(rgb-blur)*controls.y*.9;
  color=vec4(floor(rgb+.5)/255.,raw.a);
}`;

const tile = 2048;
let engine, idle;
export function retouchRenderer() { return engine?.renderer ?? "CPU"; }

function create() {
  const surface=document.createElement("canvas");
  surface.width=surface.height=1;
  const gl=surface.getContext("webgl2",{antialias:false,depth:false,failIfMajorPerformanceCaveat:true});
  if(!gl) return null;
  const info=gl.getExtension("WEBGL_debug_renderer_info");
  const renderer=gl.getParameter(info?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER);
  if(/swiftshader|llvmpipe|basic render|software/i.test(renderer)) return null;
  surface.addEventListener("webglcontextlost",e=>{e.preventDefault();engine=null;});
  surface.addEventListener("webglcontextrestored",()=>{engine=undefined;});
  const program=gl.createProgram();
  for(const [type,text] of [[gl.VERTEX_SHADER,vertex],[gl.FRAGMENT_SHADER,fragment]]){
    const shader=gl.createShader(type);
    gl.shaderSource(shader,text);
    gl.compileShader(shader);
    if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(shader));
    gl.attachShader(program,shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(program);
  if(!gl.getProgramParameter(program,gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(program));
  gl.useProgram(program);
  gl.disable(gl.DITHER);
  const loc=name=>gl.getUniformLocation(program,name);
  const textures=[0,1,2].map(()=>{
    const t=gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D,t);
    gl.texStorage2D(gl.TEXTURE_2D,1,gl.RGBA8,tile,tile);
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.NEAREST);
    return t;
  });
  gl.bindTexture(gl.TEXTURE_2D,textures[0]);
  gl.bindFramebuffer(gl.FRAMEBUFFER,gl.createFramebuffer());
  gl.uniform1i(loc("src"),0);
  return {renderer,dispose(){
    for(const t of textures) gl.deleteTexture(t);
    gl.deleteFramebuffer(gl.getParameter(gl.FRAMEBUFFER_BINDING));
    gl.useProgram(null);
    gl.deleteProgram(program);
  },run(data,w,h,s,mask,minX){
    const radius=Math.min(18,Math.max(1,Math.round(Math.max(w,h)/420))*2);
    const step=tile-2*radius;
    const rx=mask?Math.max(1,mask.w*w/2):w;
    const ry=mask?Math.max(1,mask.h*h/2):h;
    gl.uniform4f(loc("ellipse"),mask?mask.x*w+rx:w/2,mask?mask.y*h+ry:h/2,rx,ry);
    gl.uniform3f(loc("controls"),Math.min(100,Math.max(0,s.skinSmooth||0))/100,
      Math.min(100,Math.max(0,s.sharpen||0))/100,minX);
    gl.uniform1i(loc("radius"),radius);
    const src=new Uint8Array(data.buffer,data.byteOffset,data.byteLength);
    const out=new Uint8Array(data.length);
    gl.pixelStorei(gl.UNPACK_ROW_LENGTH,w);
    gl.pixelStorei(gl.PACK_ROW_LENGTH,w);
    for(let y=0;y<h;y+=step) for(let x=0;x<w;x+=step){
      const left=Math.max(0,x-radius), top=Math.max(0,y-radius);
      const tw=Math.min(w,x+step+radius)-left, th=Math.min(h,y+step+radius)-top;
      gl.texSubImage2D(gl.TEXTURE_2D,0,0,0,tw,th,gl.RGBA,gl.UNSIGNED_BYTE,src,(top*w+left)*4);
      gl.viewport(0,0,tw,th);
      gl.uniform2i(loc("extent"),tw,th);
      gl.uniform2i(loc("origin"),left,top);
      for(let pass=0;pass<2;pass++){
        gl.uniform1i(loc("pass"),pass);
        gl.uniform1i(loc("tmp"),pass);
        gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,textures[pass+1],0);
        gl.activeTexture(gl.TEXTURE1);
        gl.bindTexture(gl.TEXTURE_2D,pass?textures[1]:null);
        gl.activeTexture(gl.TEXTURE0);
        gl.drawArrays(gl.TRIANGLES,0,3);
      }
      gl.readPixels(x-left,y-top,Math.min(step,w-x),Math.min(step,h-y),gl.RGBA,gl.UNSIGNED_BYTE,out,(y*w+x)*4);
      if(gl.isContextLost() || gl.getError()!==gl.NO_ERROR) throw Error("GPU retouch failed");
    }
    data.set(out);
  }};
}

export function gpuRetouch(data,w,h,s,mask=null,minX=0) {
  if(typeof document==="undefined" || s.bgBlur || w*h<65536 || w*h>64000000) return false;
  try {
    if(engine===undefined) engine=create();
    if(!engine) return false;
    clearTimeout(idle);
    engine.run(data,w,h,s,mask,minX);
    idle=setTimeout(()=>{
      if(engine){ engine.dispose(); engine=undefined; }
    },60000);
    return true;
  } catch(e) {
    console.warn(e);
    engine?.dispose();
    engine=null;
    return false;
  }
}
