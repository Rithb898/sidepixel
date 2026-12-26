use sidepixel_display::Input;
use std::{
    io::{self, Write},
    process::{Command, Stdio},
    time::Instant,
};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    protocol::{wl_output, wl_pointer, wl_registry},
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1 as Manager,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1 as Pointer,
};

#[derive(Default)]
struct Globals {
    manager: Option<Manager>,
    output: Option<wl_output::WlOutput>,
}
delegate_noop!(Globals: ignore Manager);
delegate_noop!(Globals: ignore Pointer);
impl Dispatch<wl_registry::WlRegistry, ()> for Globals {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "zwlr_virtual_pointer_manager_v1" if version >= 2 => {
                    state.manager = Some(registry.bind(name, 2, q, ()))
                }
                "wl_output" if version >= 4 => {
                    registry.bind::<wl_output::WlOutput, _, _>(name, 4, q, ());
                }
                _ => {}
            }
        }
    }
}
impl Dispatch<wl_output::WlOutput, ()> for Globals {
    fn event(
        state: &mut Self,
        output: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event,wl_output::Event::Name{name} if name==super::OUTPUT) {
            state.output = Some(output.clone());
        }
    }
}

pub struct Controls {
    conn: Connection,
    pointer: Pointer,
    started: Instant,
}
impl Controls {
    pub fn connect() -> io::Result<Self> {
        let conn = Connection::connect_to_env().map_err(io::Error::other)?;
        let mut queue = conn.new_event_queue();
        let q = queue.handle();
        let mut state = Globals::default();
        let registry = conn.display().get_registry(&q, ());
        queue.roundtrip(&mut state).map_err(io::Error::other)?;
        queue.roundtrip(&mut state).map_err(io::Error::other)?;
        let manager = state
            .manager
            .ok_or_else(|| io::Error::other("Virtual pointer unavailable"))?;
        let output = state
            .output
            .ok_or_else(|| io::Error::other("Virtual output unavailable"))?;
        let pointer = manager.create_virtual_pointer_with_output(None, Some(&output), &q, ());
        manager.destroy();
        output.release();
        drop(registry);
        conn.roundtrip().map_err(io::Error::other)?;
        Ok(Self {
            conn,
            pointer,
            started: Instant::now(),
        })
    }

    pub fn apply(&self, event: Input) -> io::Result<()> {
        let time = self.started.elapsed().as_millis() as u32;
        let p = &self.pointer;
        use wl_pointer::ButtonState::{Pressed, Released};
        match event {
            Input::Point(x, y) => p.motion_absolute(time, x.into(), y.into(), 65536, 65536),
            Input::Move(x, y) => p.motion(time, x.into(), y.into()),
            Input::Button(down) => p.button(time, 272, if down { Pressed } else { Released }),
            Input::Right => {
                p.button(time, 273, Pressed);
                p.frame();
                p.button(time, 273, Released);
            }
            Input::Scroll(value) => p.axis(time, wl_pointer::Axis::VerticalScroll, value.into()),
            Input::Text(text) => return type_text(&text),
            Input::Key(key) => {
                let status = Command::new("wtype").args(["-k", key]).status()?;
                if !status.success() {
                    return Err(io::Error::other("wtype failed"));
                }
                return Ok(());
            }
        }
        p.frame();
        self.conn.flush().map_err(io::Error::other)
    }
}
impl Drop for Controls {
    fn drop(&mut self) {
        self.pointer.destroy();
        let _ = self.conn.flush();
    }
}

fn type_text(text: &str) -> io::Result<()> {
    let mut child = Command::new("wtype")
        .args(["-d", "0", "-"])
        .stdin(Stdio::piped())
        .spawn()?;
    let written = child.stdin.take().unwrap().write_all(text.as_bytes());
    let status = child.wait()?;
    written?;
    if !status.success() {
        return Err(io::Error::other("wtype failed"));
    }
    Ok(())
}
