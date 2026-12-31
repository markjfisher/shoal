//! Fixture ABI only. See README.md for the C caller's obligations.
use shoal::dsp::*;
use std::thread::{self, ThreadId};

const CHANNELS: usize = 16;
type Plane = [f32; MAX_FRAMES];

#[repr(C)]
pub struct Block {
    inputs: [Plane; CHANNELS],
    outputs: [Plane; CHANNELS],
}

pub struct Owner {
    control: Control,
    declaration: Rack,
    thread: ThreadId,
}
pub struct Audio {
    engine: Renderer,
    inputs: usize,
    outputs: usize,
}

#[repr(C)]
pub struct Handles {
    owner: Box<Owner>,
    audio: Box<Audio>,
}

#[unsafe(no_mangle)]
pub extern "C" fn prepare_rack(id: u32, ni: u32, no: u32, rate: u32) -> Handles {
    assert!(id >= 2 && (1..=16).contains(&ni) && (1..=16).contains(&no));
    let base = u128::from(id) << 32;
    let port = |key: u32| Port {
        id: Id(base + u128::from(key)),
        label: format!("channel {key}"),
        channel: None,
    };
    let declaration = Rack {
        master: Default::default(),
        midi: None,
        returns: None,
        id: Id(base),
        inputs: (0..ni)
            .map(|i| Inlet {
                port: port(i + 1),
                gain_db: 0.,
            })
            .collect(),
        stages: vec![],
        outputs: (0..no)
            .map(|i| {
                let mut o = Outlet::muted(port(101 + i));
                // The lifecycle probe mirrors a mono input to two named outputs.
                #[cfg(lifecycle)]
                let i = if ni == 1 && no == 2 { 0 } else { i };
                if i < ni {
                    o.sends.push(Send {
                        source: port(i + 1).id,
                        coefficient: -0.5,
                    });
                    o.dry_input = Some(port(i + 1).id);
                }
                o.mute = false;
                o
            })
            .collect(),
    };
    #[cfg(d5_sum)]
    let declaration = {
        assert_eq!((ni, no), (3, 2));
        let mut rack = declaration;
        rack.outputs[0].sends.push(Send {
            source: port(3).id,
            coefficient: 0.25,
        });
        rack
    };
    let (control, engine) = prepare(&declaration, rate).unwrap();
    Handles {
        owner: Box::new(Owner {
            control,
            declaration,
            thread: thread::current().id(),
        }),
        audio: Box::new(Audio {
            engine,
            inputs: ni as usize,
            outputs: no as usize,
        }),
    }
}

// Ownership moves back exactly once after pw_filter_destroy.
#[unsafe(no_mangle)]
pub extern "C" fn finish_rack(pair: Handles) {
    assert_eq!(thread::current().id(), pair.owner.thread);
}

#[unsafe(no_mangle)]
pub extern "C" fn edit_rack(o: &mut Owner, replace: bool) -> i32 {
    assert_eq!(thread::current().id(), o.thread);
    if replace {
        return if o.control.replace(&o.declaration).is_ok() {
            0
        } else {
            -1
        };
    }
    o.control.collect() as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn process_rack(
    a: &mut Audio,
    block: &mut Block,
    rate: u32,
    n: u32,
    mask: u32,
    fail: bool,
) -> bool {
    let inputs: [Input; CHANNELS] = std::array::from_fn(|i| {
        if fail && i == 0 {
            Input::Missing
        } else if mask & (1 << i) != 0 {
            Input::Audio(&block.inputs[i])
        } else {
            Input::Disconnected
        }
    });
    let mut outputs: [Output; CHANNELS] = std::array::from_fn(|_| Output::Disconnected);
    for (o, b) in outputs.iter_mut().zip(&mut block.outputs) {
        *o = Output::Audio(b);
    }
    a.engine
        .render(
            rate,
            n as usize,
            true,
            &inputs[..a.inputs],
            &mut outputs[..a.outputs],
        )
        .is_ok()
}
