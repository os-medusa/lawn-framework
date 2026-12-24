// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! Explicit, target-bound, non-recording level meter. No stream exists until requested.
use super::{Backend, Kind};
use pipewire as pw;
use pw::{
    properties::properties,
    spa::{
        param::audio::{AudioFormat, AudioInfoRaw},
        pod::{Object, Pod, Value, serialize::PodSerializer},
    },
    stream::{StreamBox, StreamFlags, StreamListener, StreamState},
};
use std::{
    cell::Cell,
    io::{self, Cursor},
    rc::Rc,
};
#[derive(Default)]
pub struct MeterData {
    level: Cell<f64>,
    available: Cell<bool>,
}
pub struct VolumeMonitor<'a> {
    data: Rc<MeterData>,
    _listener: StreamListener<Rc<MeterData>>,
    _stream: StreamBox<'a>,
}
impl VolumeMonitor<'_> {
    pub fn available(&self) -> bool {
        self.data.available.get()
    }
    pub fn level(&self) -> f64 {
        self.data.level.get()
    }
}
impl Backend {
    /// Only captures from this object's serial; a missing target cannot fall back to the default microphone.
    pub fn monitor(&self, id: u32) -> io::Result<VolumeMonitor<'_>> {
        let snapshot = self.snapshot();
        let target = snapshot.objects.get(&id).ok_or(io::ErrorKind::NotFound)?;
        let serial = target.property("object.serial");
        if serial.is_empty() || target.kind == Kind::Card {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let sink = if target.kind == Kind::Sink {
            "true"
        } else {
            "false"
        };
        let p = properties! {"media.type"=>"Audio","media.category"=>"Capture","media.role"=>"DSP","node.name"=>"cutefish.internal.monitor","target.object"=>serial,"stream.capture.sink"=>sink,"node.passive"=>sink,"node.dont-fallback"=>"true","node.linger"=>"true"};
        let stream =
            StreamBox::new(self.core(), "Lawn volume monitor", p).map_err(io::Error::other)?;
        let data = Rc::new(MeterData::default());
        let listener = stream
            .add_local_listener_with_user_data(data.clone())
            .state_changed(|_, d, _, v| {
                let available = v == StreamState::Streaming;
                d.available.set(available);
                if !available {
                    d.level.set(0.)
                }
            })
            .process(|stream, d| {
                let (mut peak, mut frames) = (0f64, 0usize);
                while let Some(mut buf) = stream.dequeue_buffer() {
                    if let Some(slice) = buf.datas_mut().first_mut() {
                        let off = slice.chunk().offset() as usize;
                        let len = slice.chunk().size() as usize;
                        if let Some(samples) = slice.data().and_then(|s| s.get(off..)) {
                            let end = samples.len().min(len);
                            for b in samples[..end].chunks_exact(4) {
                                let v = f32::from_le_bytes(b.try_into().unwrap());
                                if v.is_finite() {
                                    peak = peak.max(v.abs().into())
                                }
                                frames += 1;
                            }
                        }
                    }
                }
                if frames > 0 {
                    d.level.set(
                        peak.max(d.level.get() * 10_f64.powf(-1.5 * frames as f64 / 48000.))
                            .clamp(0., 1.),
                    )
                }
            })
            .register()
            .map_err(io::Error::other)?;
        let mut format = AudioInfoRaw::new();
        format.set_format(AudioFormat::F32LE);
        format.set_rate(48000);
        format.set_channels(1);
        let mut pos = [0; 64];
        pos[0] = pw::spa::sys::SPA_AUDIO_CHANNEL_MONO;
        format.set_position(pos);
        let obj = Value::Object(Object {
            type_: pw::spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
            id: pw::spa::param::ParamType::EnumFormat.as_raw(),
            properties: format.into(),
        });
        let bytes = PodSerializer::serialize(Cursor::new(Vec::new()), &obj)
            .map_err(io::Error::other)?
            .0
            .into_inner();
        stream
            .connect(
                pw::spa::utils::Direction::Input,
                None,
                StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS,
                &mut [Pod::from_bytes(&bytes).ok_or(io::ErrorKind::InvalidData)?],
            )
            .map_err(io::Error::other)?;
        Ok(VolumeMonitor {
            data,
            _listener: listener,
            _stream: stream,
        })
    }
}
