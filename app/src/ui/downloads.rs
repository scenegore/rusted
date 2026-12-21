use crate::ctx::Rcx;
use std::rc::Rc;
pub struct Downloads { pub widget: gtk::Box }
pub fn build(_ctx: &Rcx) -> Rc<Downloads> { Rc::new(Downloads { widget: gtk::Box::new(gtk::Orientation::Vertical, 0) }) }
