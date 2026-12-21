use crate::ctx::Rcx;
use std::rc::Rc;
pub struct Community { pub nav: adw::NavigationView }
impl Community { pub fn open_profile(&self, _id: model::SteamId) {} }
pub fn build(_ctx: &Rcx) -> Rc<Community> { Rc::new(Community { nav: adw::NavigationView::new() }) }
