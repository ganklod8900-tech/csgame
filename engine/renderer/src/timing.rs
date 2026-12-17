use std::sync::mpsc;
use wgpu::*;
pub struct Timer {
    query: QuerySet,
    resolve: Buffer,
    cpu: Buffer,
    period: f32,
    encoder: bool,
    rx: Option<mpsc::Receiver<bool>>,
    pub last: Option<f32>,
}
impl Timer {
    pub fn new(d: &Device, q: &Queue) -> Option<Self> {
        if !d.features().contains(Features::TIMESTAMP_QUERY) {
            return None;
        }
        let create = |usage| {
            d.create_buffer(&BufferDescriptor {
                label: Some("Timestamps"),
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        Some(Self {
            query: d.create_query_set(&QuerySetDescriptor {
                label: Some("GPU frame"),
                ty: QueryType::Timestamp,
                count: 2,
            }),
            resolve: create(BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC),
            cpu: create(BufferUsages::COPY_DST | BufferUsages::MAP_READ),
            period: q.get_timestamp_period(),
            encoder: d
                .features()
                .contains(Features::TIMESTAMP_QUERY_INSIDE_ENCODERS),
            rx: None,
            last: None,
        })
    }
    pub fn poll(&mut self) {
        if let Some(ok) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.rx = None;
            if ok {
                {
                    let mapped = self.cpu.slice(..).get_mapped_range();
                    let t = bytemuck::cast_slice::<u8, u64>(&mapped);
                    self.last = Some((t[1].saturating_sub(t[0])) as f32 * self.period * 1e-6);
                }
                self.cpu.unmap();
            }
        }
    }
    pub fn begin(&self, e: &mut CommandEncoder) {
        if self.rx.is_none() && self.encoder {
            e.write_timestamp(&self.query, 0);
        }
    }
    pub fn writes(&self, begin: bool) -> Option<RenderPassTimestampWrites<'_>> {
        (self.rx.is_none() && !self.encoder).then_some(RenderPassTimestampWrites {
            query_set: &self.query,
            beginning_of_pass_write_index: begin.then_some(0),
            end_of_pass_write_index: (!begin).then_some(1),
        })
    }
    pub fn copy(&self, e: &mut CommandEncoder) {
        if self.rx.is_none() {
            if self.encoder {
                e.write_timestamp(&self.query, 1);
            }
            e.resolve_query_set(&self.query, 0..2, &self.resolve, 0);
            e.copy_buffer_to_buffer(&self.resolve, 0, &self.cpu, 0, 16)
        }
    }
    pub fn schedule(&mut self) {
        if self.rx.is_none() {
            let (tx, rx) = mpsc::channel();
            self.cpu.slice(..).map_async(MapMode::Read, move |r| {
                let _ = tx.send(r.is_ok());
            });
            self.rx = Some(rx);
        }
    }
}
