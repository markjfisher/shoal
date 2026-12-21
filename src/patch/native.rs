use super::*;
use pipewire::{
    core::Core,
    link::Link,
    properties::properties,
    proxy::{ProxyListener, ProxyT},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Default)]
pub struct Events {
    bound: Option<u32>,
    removed: bool,
    error: Option<String>,
}
pub type Errors = Rc<RefCell<HashMap<u32, Rc<RefCell<Events>>>>>;
pub fn error(errors: &Errors, id: u32, reason: &str) -> bool {
    if let Some(events) = errors.borrow().get(&id) {
        events.borrow_mut().error = Some(reason.into());
        true
    } else {
        false
    }
}
pub struct Handle {
    _hook: ProxyListener,
    proxy: Link,
    events: Rc<RefCell<Events>>,
    errors: Errors,
}
impl Drop for Handle {
    fn drop(&mut self) {
        self.errors
            .borrow_mut()
            .remove(&self.proxy.upcast_ref().id());
    }
}
impl Handle {
    pub fn create(core: &Core, errors: &Errors, p: Pair, index: usize) -> Result<Self, String> {
        let Pair((on, op), (inn, ip)) = p;
        let mut port = ip.id;
        // QA-only rejection by the real private server, never a replacement endpoint.
        if cfg!(any(feature = "gui-qa", feature = "service-qa"))
            && index == 1
            && std::env::var_os("SHOAL_TEST_REJECT_RIGHT").is_some()
        {
            port = u32::MAX - 1;
        }
        let link: Link = core
            .create_object(
                "link-factory",
                &properties! {
                    "link.output.node"=>on.id.to_string(),
                    "link.output.port"=>op.id.to_string(),
                    "link.input.node"=>inn.id.to_string(),
                    "link.input.port"=>port.to_string(),
                    "object.linger"=>"false"
                },
            )
            .map_err(|e| e.to_string())?;
        let events = Rc::new(RefCell::new(Events::default()));
        let bound = events.clone();
        let removed = events.clone();
        let failed = events.clone();
        let hook = link
            .upcast_ref()
            .add_listener_local()
            .bound(move |id| bound.borrow_mut().bound = Some(id))
            .removed(move || removed.borrow_mut().removed = true)
            .error(move |_, _, reason| failed.borrow_mut().error = Some(reason.into()))
            .register();
        errors
            .borrow_mut()
            .insert(link.upcast_ref().id(), events.clone());
        Ok(Self {
            _hook: hook,
            proxy: link,
            events,
            errors: errors.clone(),
        })
    }
}
impl super::worker::Creation for Handle {
    fn removed_cleanly(&self) -> bool {
        let e = self.events.borrow();
        e.removed && e.error.is_none()
    }
    fn global(&self) -> Result<Option<u32>, String> {
        let e = self.events.borrow();
        if let Some(msg) = &e.error {
            Err(msg.clone())
        } else if e.removed {
            Err("Creation proxy was removed".into())
        } else {
            Ok(e.bound)
        }
    }
}
