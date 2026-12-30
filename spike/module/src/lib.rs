use proto::*; use rustbridge::*; use std::{cell::RefCell,ffi::c_void};
struct S{ctx:egui::Context,text:String,host:HostApi,svc:String}
thread_local!{static ST:RefCell<Option<S>>=const{RefCell::new(None)};}
#[derive(Default)] pub struct M;
#[async_trait] impl Plugin for M{
 async fn on_start(&self,_:&PluginContext)->PluginResult<()>{
  register_binary_handler(ATTACH,attach);register_binary_handler(FRAME,frame);
  register_binary_handler(SERVICE,|_,b|Ok([b"svc:",b].concat())); register_binary_handler(PANIC,|_,_|panic!("panel bug")); Ok(())}
 async fn handle_request(&self,_:&PluginContext,t:&str,_:&[u8])->PluginResult<Vec<u8>>{Err(PluginError::UnknownMessageType(t.into()))}
 async fn on_stop(&self,_:&PluginContext)->PluginResult<()>{Ok(())}
}
fn attach(_:&PluginHandle,b:&[u8])->Result<Vec<u8>,PluginError>{
 assert_eq!(b.len(),size_of::<HostApi>()); let host=unsafe{std::ptr::read_unaligned(b.as_ptr() as *const HostApi)};
 ST.with(|s|*s.borrow_mut()=Some(S{ctx:Default::default(),text:String::new(),host,svc:String::new()})); Ok(vec![])}
unsafe extern "C" fn sink(c:*mut c_void,p:*const u8,n:usize){unsafe{(*(c as *mut Vec<u8>)).extend_from_slice(std::slice::from_raw_parts(p,n))}}
fn frame(_:&PluginHandle,b:&[u8])->Result<Vec<u8>,PluginError>{ let i:FrameIn=dec(b); ST.with(|s|{let mut s=s.borrow_mut();let s=s.as_mut().unwrap();
 let mut ri=egui::RawInput{screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,i.size.into())),time:Some(i.time),focused:i.focused,..Default::default()};
 ri.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point=Some(i.ppp);
 for e in i.events{ri.events.push(match e{Ev::Text(t)=>egui::Event::Text(t),Ev::Move(p)=>egui::Event::PointerMoved(p.into()),Ev::Button(p,d)=>egui::Event::PointerButton{pos:p.into(),button:egui::PointerButton::Primary,pressed:d,modifiers:Default::default()}})}
 let ctx=s.ctx.clone(); let (text,svc,host)=(&mut s.text,&mut s.svc,s.host);
 let out=ctx.run_ui(ri,|ui|{ ui.text_edit_singleline(text); if ui.button("call").clicked(){ let mut r:Vec<u8>=vec![]; unsafe{(host.call_service)(host.ctx,text.as_ptr(),text.len(),sink,&mut r as *mut _ as *mut c_void)}; *svc=String::from_utf8(r).unwrap(); } ui.label(svc.as_str()); for n in 0..200{ui.label(format!("row {n} lorem ipsum dolor sit amet"));}});
 let id=|t:egui::TextureId|match t{egui::TextureId::Managed(n)=>n,egui::TextureId::User(n)=>n|1<<63};
 let set=out.textures_delta.set.iter().map(|(t,d)|{let egui::ImageData::Color(c)=&d.image;Tex{id:id(*t),pos:d.pos.map(|p|p.map(|x|x as u32)),size:c.size.map(|x|x as u32),rgba:c.pixels.iter().flat_map(|p|p.to_array()).collect()}}).collect();
 let free=out.textures_delta.free.iter().map(|t|id(*t)).collect(); let ime=out.platform_output.ime.is_some();
 let repaint_ms=out.viewport_output[&egui::ViewportId::ROOT].repaint_delay.as_millis().min(u64::MAX as u128) as u64;
 let prims=ctx.tessellate(out.shapes,out.pixels_per_point).into_iter().filter_map(|p|match p.primitive{egui::epaint::Primitive::Mesh(m)=>{let mut v=Vec::with_capacity(m.vertices.len()*20);for x in &m.vertices{for f in [x.pos.x,x.pos.y,x.uv.x,x.uv.y]{v.extend(f.to_le_bytes())}v.extend(x.color.to_array())}
  Some(Prim{clip:[p.clip_rect.min.x,p.clip_rect.min.y,p.clip_rect.max.x,p.clip_rect.max.y],tex:id(m.texture_id),idx:m.indices,vtx:v})}_=>None}).collect();
 Ok(enc(&FrameOut{set,free,prims,ime,repaint_ms,debug:format!("text={text:?} svc={svc:?}")}))})}
rustbridge_entry!(M::default);
pub use rustbridge::ffi_exports::*;
