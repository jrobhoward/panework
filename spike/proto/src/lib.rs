use serde::{Serialize,Deserialize};
use std::ffi::c_void;
pub const ATTACH:u32=1; pub const FRAME:u32=2; pub const SERVICE:u32=3; pub const PANIC:u32=4;
pub type Sink=unsafe extern "C" fn(*mut c_void,*const u8,usize);
#[repr(C)] #[derive(Clone,Copy)]
pub struct HostApi{ pub size:u32, pub abi:u32, pub ctx:*mut c_void,
  pub call_service:unsafe extern "C" fn(*mut c_void,*const u8,usize,Sink,*mut c_void)->i32 }
#[derive(Serialize,Deserialize,Debug)]
pub enum Ev{ Text(String), Move([f32;2]), Button([f32;2],bool) }
#[derive(Serialize,Deserialize)]
pub struct FrameIn{ pub size:[f32;2], pub ppp:f32, pub time:f64, pub focused:bool, pub events:Vec<Ev> }
#[derive(Serialize,Deserialize)]
pub struct Tex{ pub id:u64, pub pos:Option<[u32;2]>, pub size:[u32;2], #[serde(with="bytes")] pub rgba:Vec<u8> }
#[derive(Serialize,Deserialize)]
pub struct Prim{ pub clip:[f32;4], pub tex:u64, pub idx:Vec<u32>, #[serde(with="bytes")] pub vtx:Vec<u8> }
#[derive(Serialize,Deserialize)]
pub struct FrameOut{ pub set:Vec<Tex>, pub free:Vec<u64>, pub prims:Vec<Prim>, pub ime:bool, pub repaint_ms:u64, pub debug:String }
mod bytes{ use serde::*; 
 pub fn serialize<S:Serializer>(v:&[u8],s:S)->Result<S::Ok,S::Error>{s.serialize_bytes(v)}
 pub fn deserialize<'d,D:Deserializer<'d>>(d:D)->Result<Vec<u8>,D::Error>{ struct V; impl<'d> de::Visitor<'d> for V{type Value=Vec<u8>; fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("bytes")} fn visit_bytes<E>(self,b:&[u8])->Result<Vec<u8>,E>{Ok(b.to_vec())} fn visit_byte_buf<E>(self,b:Vec<u8>)->Result<Vec<u8>,E>{Ok(b)}} d.deserialize_byte_buf(V)} }
pub fn enc<T:Serialize>(t:&T)->Vec<u8>{postcard::to_stdvec(t).unwrap()}
pub fn dec<'a,T:Deserialize<'a>>(b:&'a[u8])->T{postcard::from_bytes(b).unwrap()}
