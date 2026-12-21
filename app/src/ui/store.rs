use crate::ctx::Rcx;
use std::rc::Rc;
pub struct StorePage { pub nav: adw::NavigationView }
impl StorePage { pub fn open_app(&self, _id: model::AppId) {} }
pub fn build(_ctx: &Rcx) -> Rc<StorePage> { Rc::new(StorePage { nav: adw::NavigationView::new() }) }
