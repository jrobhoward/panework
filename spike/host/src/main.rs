use proto::*; use rustbridge_consumer::*; use std::{collections::HashMap,ffi::c_void,sync::Arc,time::Instant};
struct Hub{b:NativePlugin}
unsafe extern "C" fn call_service(c:*mut c_void,p:*const u8,n:usize,s:Sink,sc:*mut c_void)->i32{ let h=unsafe{&*(c as *const Hub)}; let r=h.b.call_raw(SERVICE,unsafe{std::slice::from_raw_parts(p,n)}).unwrap(); unsafe{s(sc,r.as_ptr(),r.len())}; 0}
fn main(){ let a=std::env::args().nth(1).unwrap(); let b=std::env::args().nth(2).unwrap();
 let cfg=PluginConfig::default().with_worker_threads(1); let load=|p:&str|{let t=Instant::now();let r=NativePluginLoader::load_with_config(p,&cfg,None).unwrap();println!("load {:?}",t.elapsed());r};
 let pa=load(&a); let hub=Box::new(Hub{b:load(&b)});
 let api=HostApi{size:size_of::<HostApi>() as u32,abi:1,ctx:&*hub as *const _ as *mut c_void,call_service};
 pa.call_raw(ATTACH,unsafe{std::slice::from_raw_parts(&api as *const _ as *const u8,size_of::<HostApi>())}).unwrap();
 let ctx=egui::Context::default(); let mut tex:HashMap<u64,egui::TextureHandle>=HashMap::new(); let mut t=0.0;
 let mut step=|ev:Vec<Ev>|{ t+=1.0/60.0; let i=enc(&FrameIn{size:[400.,900.],ppp:2.0,time:t,focused:true,events:ev}); let t0=Instant::now(); let raw=pa.call_raw(FRAME,&i).unwrap(); let t1=t0.elapsed(); let o:FrameOut=dec(&raw); 
  let mut meshes=0; let out=ctx.run_ui(egui::RawInput{screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(1000.,1000.))),..Default::default()},|ui|{
   for x in &o.set{ let img=egui::ColorImage::new([x.size[0] as usize,x.size[1] as usize],x.rgba.chunks_exact(4).map(|c|egui::Color32::from_rgba_premultiplied(c[0],c[1],c[2],c[3])).collect()); match x.pos{None=>{tex.insert(x.id,ui.ctx().load_texture("m",img,Default::default()));}Some(p)=>tex.get_mut(&x.id).unwrap().set_partial([p[0] as usize,p[1] as usize],img,Default::default())}}
   let off=egui::vec2(100.,50.); for p in &o.prims{ let mut m=egui::Mesh::with_texture(tex[&p.tex].id()); m.indices=p.idx.clone(); for v in p.vtx.chunks_exact(20){let f=|k:usize|f32::from_le_bytes(v[k..k+4].try_into().unwrap()); m.vertices.push(egui::epaint::Vertex{pos:egui::pos2(f(0),f(4))+off,uv:egui::pos2(f(8),f(12)),color:egui::Color32::from_rgba_premultiplied(v[16],v[17],v[18],v[19])});} assert!(m.is_valid());
    let c=egui::Rect::from_min_max(egui::pos2(p.clip[0],p.clip[1]),egui::pos2(p.clip[2],p.clip[3])).translate(off); ui.painter().with_clip_rect(c).add(egui::Shape::Mesh(Arc::new(m))); meshes+=1;}});
  assert!(!out.shapes.is_empty()); out.drop_without_applying_deltas(); (raw.len(),t1,t0.elapsed(),meshes,o) };
 let show=|l:&str,r:&(usize,std::time::Duration,std::time::Duration,usize,FrameOut)|println!("{l:8} bytes={} module={:?} total={:?} meshes={} texset={} ime={} repaint_ms={} {}",r.0,r.1,r.2,r.3,r.4.set.len(),r.4.ime,r.4.repaint_ms,r.4.debug);
 show("first",&step(vec![])); show("second",&step(vec![]));
 let p=[40.,16.]; step(vec![Ev::Move(p)]); step(vec![Ev::Button(p,true)]); step(vec![Ev::Button(p,false)]); show("focused",&step(vec![])); show("typed",&step(vec![Ev::Text("héllo".into())]));
 let q=[20.,38.]; step(vec![Ev::Move(q)]); step(vec![Ev::Button(q,true)]); show("clicked",&step(vec![Ev::Button(q,false)]));
 let mut v:Vec<_>=(0..300).map(|_|{let r=step(vec![]);(r.1,r.2,r.0)}).collect(); v.sort(); println!("idle p50 module={:?} p99={:?}; total p50={:?}; bytes={}",v[150].0,v[297].0,{let mut w:Vec<_>=v.iter().map(|x|x.1).collect();w.sort();w[150]},v[150].2);
 println!("panic -> {:?}; state {:?}",pa.call_raw(PANIC,&[]).map_err(|e|e.to_string()),pa.state()); println!("next frame after panic -> {:?}",pa.call_raw(FRAME,&enc(&FrameIn{size:[1.,1.],ppp:1.,time:99.,focused:false,events:vec![]})).map(|v|v.len()).map_err(|e|e.to_string()));
 println!("other module state {:?}",hub.b.state()); }
