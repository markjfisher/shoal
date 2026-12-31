use shoal::dsp::*;

pub fn port(n: u128) -> Port {
    Port {
        id: Id(n),
        label: "Repeated".into(),
        channel: Some("AUX0".into()),
    }
}
pub fn rack(inputs: usize, outputs: usize) -> Rack {
    Rack {
        master: Default::default(),
        returns: None,
        midi: None,
        id: Id(999),
        inputs: (1..=inputs)
            .map(|i| Inlet {
                port: port(i as u128),
                gain_db: 0.,
            })
            .collect(),
        stages: vec![],
        outputs: (0..outputs)
            .map(|i| {
                let mut o = Outlet::muted(port(100 + i as u128));
                o.mute = false;
                o.sends.push(Send {
                    source: Id(1),
                    coefficient: 1.,
                });
                o
            })
            .collect(),
    }
}
pub fn addr(key: Key) -> Address {
    Address {
        rack: Id(999),
        processor: Id(100),
        key,
    }
}
