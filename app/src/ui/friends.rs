use crate::ctx::Rcx;
use std::rc::Rc;
pub struct Friends { pub widget: gtk::Box }
impl Friends { pub fn open_chat(&self, _id: model::SteamId) {} }
pub fn build(_ctx: &Rcx) -> Rc<Friends> { Rc::new(Friends { widget: gtk::Box::new(gtk::Orientation::Vertical, 0) }) }
