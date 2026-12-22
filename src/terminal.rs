use crate::remote::{Host, Pane};
use eframe::egui::{self, Event, Key};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use std::{io::{Read,Write}, sync::{Arc,Mutex,mpsc}, thread};

pub fn args(h:&Host,p:&Pane)->Vec<String>{
    vec!["-tt".into(),"-oRemoteCommand=none".into(),"-oStrictHostKeyChecking=yes".into(),"--".into(),h.alias.clone(),h.attach(p)]
}

pub fn command(h:&Host,p:&Pane)->String{
    format!("ssh -tt -oRemoteCommand=none -oStrictHostKeyChecking=yes -- {} \"{}\"",
        h.alias,h.attach(p).replace('"',"\\\"").replace('$',"\\$"))
}

pub fn external(h:&Host,p:&Pane,terminal:&str)->std::io::Result<()>{
    let mut cmd = if cfg!(target_os="macos") {
        let mut c=std::process::Command::new("osascript");
        c.args(["-e","on run argv","-e","tell application \"Terminal\" to do script (item 1 of argv)","-e","end run","--",&command(h,p)]);
        c
    } else {
        let mut c=std::process::Command::new(terminal);
        c.args(["-e","ssh"]).args(args(h,p));
        c
    };
    let mut child=cmd.spawn()?;
    thread::spawn(move || {let _=child.wait();});
    Ok(())
}

type Point = (usize, usize);

#[derive(Clone, Copy, Default)]
struct Selection {
    anchor: Point,
    end: Point,
}

impl Selection {
    fn range(self, row: usize, width: usize) -> Option<std::ops::Range<usize>> {
        let (start, end) = (self.anchor.min(self.end), self.anchor.max(self.end));
        if row < start.0 || row > end.0 || start == end {
            return None;
        }
        let left = if row == start.0 { start.1.min(width) } else { 0 };
        let right = if row == end.0 { end.1.min(width) } else { width };
        Some(left..right)
    }

    fn text(self, lines: &[String]) -> String {
        lines.iter().enumerate().filter_map(|(row, line)| {
            let range = self.range(row, line.chars().count())?;
            Some(line.chars().skip(range.start).take(range.len()).collect::<String>())
        }).collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_exact_selection_in_either_direction() {
        let lines = ["outside".into(), "aβc".into(), "".into(), "some text".into()];
        let a = (1, 1);
        let b = (3, 4);
        assert_eq!(Selection { anchor: a, end: b }.text(&lines), "βc\n\nsome");
        assert_eq!(Selection { anchor: b, end: a }.text(&lines), "βc\n\nsome");
        assert_eq!(Selection { anchor: a, end: (1, 2) }.text(&lines), "β");
        assert_eq!(Selection::default().text(&lines), "");
    }
}

pub struct Tab{
    pub name:String,
    pub server_id: usize,
    master:Box<dyn MasterPty+Send>,
    child:Box<dyn portable_pty::Child+Send+Sync>,
    screen:Arc<Mutex<vt100::Parser>>,
    input:mpsc::SyncSender<Vec<u8>>,
    size:PtySize,
    closed:bool,
    scroll:usize,
    selection: Selection,
    selected_text: String,
    copied_until: Option<std::time::Instant>,
}
impl Drop for Tab{
    fn drop(&mut self){
        let _=self.child.kill();
        let _=self.child.wait();
    }
}
impl Tab{
    pub fn open(server_id:usize,name:String,h:&Host,p:&Pane,ctx:egui::Context)->Option<Self>{
        let size=PtySize{rows:24,cols:80,pixel_width:0,pixel_height:0};
        let pair=native_pty_system().openpty(size).ok()?;
        let mut reader=pair.master.try_clone_reader().ok()?;
        let mut writer=pair.master.take_writer().ok()?;
        let mut cmd=CommandBuilder::new("ssh");
        cmd.args(args(h,p));
        cmd.env("TERM","xterm-256color");
        let child=pair.slave.spawn_command(cmd).ok()?;
        drop(pair.slave);
        let screen=Arc::new(Mutex::new(vt100::Parser::new(24,80,1000)));
        let view=screen.clone();
        thread::spawn(move||{
            let mut buf=[0;8192];
            while let Ok(n)=reader.read(&mut buf){
                if n==0 {break;}
                view.lock().unwrap().process(&buf[..n]);
                ctx.request_repaint();
            }
            ctx.request_repaint();
        });
        let (input,rx)=mpsc::sync_channel::<Vec<u8>>(32);
        thread::spawn(move||{
            for bytes in rx { if writer.write_all(&bytes).is_err(){break;} }
        });
        Some(Self{server_id,name,master:pair.master,child,screen,input,size,closed:false,scroll:0,
            selection:Selection::default(),selected_text:String::new(),copied_until:None})
    }
    pub fn show(&mut self,ui:&mut egui::Ui,active:bool){
        if !matches!(self.child.try_wait(),Ok(None)){ self.closed=true; }
        if self.closed{ui.label("Disconnected. Close this tab and attach again.");}
        let mut copy_selection = false;
        let mut copy_screen = false;
        ui.horizontal_wrapped(|ui| {
            copy_selection = ui.add_enabled(!self.selected_text.is_empty(),
                egui::Button::new("Copy selection")).clicked();
            copy_screen = ui.button("Copy screen").clicked();
            if self.copied_until.is_some_and(|t| t > std::time::Instant::now()) {
                ui.label("Copied");
            } else {
                ui.weak(if cfg!(target_os = "macos") {
                    "Drag to select · Cmd+C"
                } else {
                    "Drag to select · Ctrl+Shift+C"
                });
            }
        });
        let font=egui::FontId::monospace(14.);
        let (cw,ch)=ui.fonts(|f|(f.glyph_width(&font,'M'),f.row_height(&font)));
        let cols=(ui.available_width()/cw).clamp(10.,300.) as u16;
        let rows=(ui.available_height()/ch).clamp(3.,150.) as u16;
        let area = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(area, egui::Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Text);
        if response.hovered() {
            let dy=ui.input(|i|i.raw_scroll_delta.y);
            self.scroll=(self.scroll as f32+dy/ch).clamp(0.,1000.) as usize;
            if dy != 0. { self.selection = Selection::default(); }
        }
        if (rows,cols)!=(self.size.rows,self.size.cols){
            self.size.rows=rows; self.size.cols=cols;
            let _=self.master.resize(self.size);
            self.screen.lock().unwrap().set_size(rows,cols);
            self.selection = Selection::default();
        }
        let (lines, (r,c), hide_cursor) = {
            let mut parser = self.screen.lock().unwrap();
            parser.set_scrollback(self.scroll);
            let screen = parser.screen();
            (screen.rows(0,cols).collect::<Vec<String>>(), screen.cursor_position(), screen.hide_cursor())
        };
        let point = |pos: egui::Pos2| {
            let delta = pos - area.min;
            let row = (delta.y / ch).floor().clamp(0., (rows-1) as f32) as usize;
            let col = (delta.x / cw).round().clamp(0., cols as f32) as usize;
            (row, col)
        };
        if response.clicked() {
            self.selection = Selection::default();
        }
        if response.drag_started() {
            if let Some(pos) = ui.input(|i| i.pointer.press_origin()) {
                self.selection = Selection { anchor:point(pos), end:point(pos) };
            }
        }
        if response.dragged() || response.drag_stopped() {
            if let Some(pos) = response.interact_pointer_pos() {
                self.selection.end = point(pos);
            }
        }
        let selected = self.selection.text(&lines);
        // Never copy unrelated output if the shell scrolled after a drag.
        if !response.dragged() && !response.drag_stopped() && selected != self.selected_text {
            self.selection = Selection::default();
            self.selected_text.clear();
        } else {
            self.selected_text = selected;
        }
        let painter = ui.painter_at(area);
        for (i,line) in lines.iter().enumerate(){
            let origin = area.min + egui::vec2(0., i as f32 * ch);
            if let Some(range) = self.selection.range(i, line.chars().count()) {
                let pos = origin + egui::vec2(range.start as f32 * cw, 0.);
                let size = egui::vec2(range.len() as f32 * cw, ch);
                painter.rect_filled(egui::Rect::from_min_size(pos, size), 0., egui::Color32::from_rgb(28, 86, 135));
            }
            painter.text(origin,egui::Align2::LEFT_TOP,line,font.clone(),egui::Color32::LIGHT_GRAY);
        }
        let focused = active && ui.input(|i|i.focused);
        let shortcut = focused && ui.input(|i| i.events.iter().any(|event| match event {
            Event::Copy => true,
            Event::Key { key: Key::C, pressed: true, modifiers, .. } =>
                modifiers.mac_cmd || (modifiers.ctrl && modifiers.shift),
            _ => false,
        }));
        if copy_screen || ((copy_selection || shortcut) && !self.selected_text.is_empty()) {
            let text = if copy_screen { lines.join("\n").trim_end_matches('\n').to_owned() }
                else { self.selected_text.clone() };
            ui.ctx().copy_text(text);
            self.copied_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
            ui.ctx().request_repaint();
        }
        if self.scroll==0 && !hide_cursor{
            let pos=area.min+egui::vec2(c as f32*cw,(r+1) as f32*ch-2.);
            ui.painter().line_segment([pos,pos+egui::vec2(cw,0.)],(2.,egui::Color32::LIGHT_GREEN));
        }
        if self.closed || !focused{return;}
        for e in ui.input(|i|i.events.clone()){
            let bytes=match e{
                Event::Text(t)=>t.into_bytes(),
                Event::Paste(t) if !t.chars().any(char::is_control)=>t.into_bytes(),
                Event::Copy if !cfg!(target_os="macos") && self.selected_text.is_empty()
                        && ui.input(|i|i.modifiers.ctrl && !i.modifiers.shift) => vec![3],
                  Event::Copy=>continue,
                  Event::Key { key:Key::C, modifiers, .. } if modifiers.mac_cmd
                      || (modifiers.ctrl && (modifiers.shift || !self.selected_text.is_empty())) => continue,
                Event::Key{key,pressed:true,modifiers,..}=>{
                    if modifiers.ctrl && (Key::A..=Key::Z).contains(&key) {
                        vec![key as u8-Key::A as u8+1]
                    } else {
                        let seq=match key{
                            Key::Enter=>"\r",Key::Tab=>"\t",Key::Backspace=>"\x7f",Key::Escape=>"\x1b",
                            Key::ArrowUp=>"\x1b[A",Key::ArrowDown=>"\x1b[B",Key::ArrowRight=>"\x1b[C",Key::ArrowLeft=>"\x1b[D",
                            Key::Home=>"\x1b[H",Key::End=>"\x1b[F",Key::Delete=>"\x1b[3~",Key::PageUp=>"\x1b[5~",Key::PageDown=>"\x1b[6~",
                            _=>continue
                        };
                        seq.as_bytes().to_vec()
                    }
                }
                _=>continue
            };
            self.scroll=0;
            if self.input.try_send(bytes).is_err(){self.closed=true;break;}
        }
    }
}
