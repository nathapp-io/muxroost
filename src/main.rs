mod connect;
mod alerts;
mod remote;
mod terminal;
use eframe::egui::{self,ViewportCommand as Win};
use remote::{Config,Host,Pane,valid};
use std::{sync::mpsc, time::{Instant,Duration}};
use terminal::Tab;

struct Server {
    alerts:alerts::Alerts, host: Host, panes: Vec<Pane>, status:String, details:String, next:Instant, busy:bool, paused:bool,
    generation: u64,
    pending: Option<tokio::task::AbortHandle>,
}
enum Task { Poll, Refresh, Preview(Pane), Create(Option<Pane>) }
struct Reply { id:usize, generation:u64, rows:Result<Vec<Pane>,String>, message:Option<String> }
struct App {
    runtime:tokio::runtime::Runtime, tx:mpsc::Sender<Reply>, rx:mpsc::Receiver<Reply>,
    servers:Vec<Server>, terminal:String, text:String, alias:String, username:String, filter:String, aliases:Vec<String>,
    quiet:bool, pinned:bool, mini:bool, tabs:Vec<Tab>, selected:Option<usize>,
}
impl App {
    fn new()->Self{
        let (tx,rx)=mpsc::channel();
        let mut text=String::new();
        let config=match std::env::args().nth(1){
            Some(file)=>std::fs::read_to_string(file).ok().and_then(|s|toml::from_str::<Config>(&s).ok())
                .unwrap_or_else(||{text="Cannot read config. Check the TOML file.".into();Config::default()}),
            None=>Config::default()
        };
        let mut app=Self{runtime:tokio::runtime::Runtime::new().unwrap(),tx,rx,servers:vec![],
            terminal:config.terminal.unwrap_or_else(connect::default_terminal),text,alias:String::new(),username:String::new(),aliases:connect::aliases(),filter:String::new(),
            quiet:true,pinned:false,mini:false,tabs:vec![],selected:None};
        for h in config.hosts{app.add(h);}
        app
    }
    fn add(&mut self,mut host:Host){
        if host.tmux_path.as_deref().is_some_and(|p| !remote::valid_tmux_path(p)) {
            self.text="tmux_path must be an absolute executable path ending in /tmux, without spaces or shell syntax.".into();
            return;
        }
        host.alias = match remote::parse_destination(&host.alias, "") {
            Ok(alias) => alias,
            Err(message) => { self.text=message; return; }
        };
        if host.socket.as_deref().is_some_and(|s|!valid(s)){
            self.text="Invalid tmux socket in config. Use a socket name such as work, or omit socket for the default server.".into();return;
        }
        if let Some(s)=self.servers.iter_mut().find(|s|s.host.alias==host.alias && s.host.socket==host.socket){
            if !s.busy { s.status="Connecting".into(); s.details.clear(); }
            s.paused=false;
            s.next=Instant::now();
            return;
        }
        self.servers.push(Server{alerts:Default::default(),host,panes:vec![],status:"Connecting".into(),details:String::new(),next:Instant::now(),busy:false,paused:false,generation:0,pending:None});
    }
    fn start(&mut self,id:usize,task:Task,ctx:&egui::Context){
        let s=&mut self.servers[id];
        if s.busy{return;}
        // Only passive inventory can be superseded by an explicit action.
        if let Some(pending) = s.pending.take() { pending.abort(); }
        s.generation += 1;
        let generation = s.generation;
        s.busy = !matches!(&task, Task::Poll) || s.status == "Connecting";
        let h=s.host.clone();
        let tx=self.tx.clone();
        let ctx=ctx.clone();
        s.pending = Some(self.runtime.spawn(async move{
            let mut rows=h.list().await;
            let mut message=None;
            let target=match &task{Task::Preview(p)|Task::Create(Some(p))=>Some(p),_=>None};
            if target.is_some_and(|p|!rows.as_ref().is_ok_and(|v|v.contains(p))){
                message=Some("Target changed. Select again.".into());
            }else{
                match task{
                    Task::Poll|Task::Refresh=>{},
                    Task::Preview(p)=>{
                        message=Some(match h.run(&format!("capture-pane -p -t %{} -S -100",p.pane)).await{
                            Ok(v)=>{let lines:Vec<_>=v.lines().collect();
                                format!("{} · %{}\n{}",h.alias,p.pane,lines[lines.len().saturating_sub(100)..].join("\n").chars().filter(|c|!c.is_control()||*c=='\n').collect::<String>())},
                            Err(e)=>e,
                        });
                    }
                    Task::Create(target)=>{
                        let op=target.map(|p|format!("new-window -d -t '${}'",p.session)).unwrap_or_else(||"new-session -d".into());
                        message=Some(if h.run(&op).await.is_ok(){"Created".into()}else{"Creation unconfirmed. Inspect before retrying.".into()});
                        rows=h.list().await;
                    }
                }
            }
            let _=tx.send(Reply{id,generation,rows,message});
            ctx.request_repaint();
        }).abort_handle());
    }
    fn dashboard(&mut self,ui:&mut egui::Ui){
        let accent = egui::Color32::from_rgb(91,210,189);
        ui.add_space(6.);
        egui::Frame::group(ui.style()).inner_margin(12).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.heading("SSH connection");
                if !self.aliases.is_empty() {
                    egui::ComboBox::from_id_salt("ssh_hosts")
                        .selected_text("Saved hosts")
                        .show_ui(ui, |ui| {
                            for host in &self.aliases {
                                if ui.selectable_value(&mut self.alias, host.clone(), host.as_str()).clicked() {
                                    self.username.clear();
                                }
                            }
                        });
                }
            });

            let field = |ui: &mut egui::Ui, label: &str, value: &mut String, example: &str| {
                let title = ui.label(egui::RichText::new(label).size(16.).strong().color(egui::Color32::WHITE));
                let border = egui::Stroke::new(1., egui::Color32::from_rgb(110, 133, 155));
                let response = egui::Frame::new()
                    .fill(egui::Color32::from_rgb(13, 22, 32))
                    .stroke(border)
                    .corner_radius(5)
                    .inner_margin(9)
                    .show(ui, |ui| {
                        let width = ui.available_width();
                        ui.add(egui::TextEdit::singleline(value)
                            .frame(false)
                            .desired_width(width)
                            .hint_text(egui::RichText::new(example).color(egui::Color32::from_rgb(164, 184, 202))))
                    }).inner;
                response.labelled_by(title.id)
            };
            let input = field(ui, "Host", &mut self.alias, "Hostname, IP address or SSH alias");
            let user = field(ui, "Username", &mut self.username, "Optional — use SSH config if blank");
            let enter = (input.lost_focus() || user.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let connect = egui::Button::new(egui::RichText::new("Connect").strong().color(egui::Color32::BLACK))
                .fill(accent).min_size(egui::vec2(110., 32.));
            if ui.add_enabled(!self.alias.trim().is_empty(), connect).clicked() || enter {
                self.text.clear();
                match remote::parse_destination(&self.alias, &self.username) {
                    Ok(alias) => self.add(Host{alias, socket:None, tmux_path:None}),
                    Err(message) => self.text=message,
                }
            }
            if !self.alias.is_empty() {
                match remote::parse_destination(&self.alias, &self.username) {
                    Ok(target) => { ui.weak(format!("SSH destination   {target}")); }
                    Err(reason) => { ui.colored_label(egui::Color32::LIGHT_RED,reason); }
                }
            }
        });
        if !self.text.is_empty(){
            ui.group(|ui|{
                if ui.button("Dismiss").clicked(){self.text.clear();}
                egui::ScrollArea::both().id_salt("preview").max_height(180.).show(ui, |ui|{
                    ui.monospace(&self.text);
                });
            });
        }
        if self.servers.is_empty() {
            ui.add_space(22.);
            ui.heading("No hosts connected");
            ui.label("Use the same alias you use after ssh. MuxRoost checks for existing tmux sessions without attaching.");
            ui.weak("Background SSH requires a verified host key and a login that works without prompts.");
            return;
        }
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui|{
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Filter sessions").desired_width(200.));
            ui.checkbox(&mut self.quiet, "Quiet mode");
        });
        let mut work=None;
        for (id,s) in self.servers.iter_mut().enumerate(){
            ui.add_space(8.);
            ui.separator();
            let host=format!("{} / {}",s.host.alias,s.host.socket.as_deref().unwrap_or("default"));
            let connected=matches!(s.status.as_str(),"Online"|"No server");
            if s.status == "Disconnected" {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&host);
                    ui.weak("Disconnected");
                    if ui.button("Reconnect").clicked() {
                        s.status = "Connecting".into();
                        s.paused = false;
                        work = Some((id,Task::Refresh));
                    }
                });
                continue;
            }
            let waiting=s.status=="Connecting";
            ui.horizontal_wrapped(|ui|{
                ui.heading(&host);
                let color=if connected {accent} else if waiting {egui::Color32::GRAY} else {egui::Color32::LIGHT_RED};
                let state=match s.status.as_str(){
                    "Online"=>format!("Connected · {} panes",s.panes.len()),
                    "No server"=>"Connected · no sessions".into(),
                    other=>other.to_string(),
                };
                ui.colored_label(color,state);
                if s.busy {ui.spinner();}
            });
            let hint=connect::hint(&s.status);
            if !hint.is_empty(){ui.label(hint);}
            ui.horizontal_wrapped(|ui|{
                if !waiting && ui.add_enabled(!s.busy,egui::Button::new(if connected{"Refresh"}else{"Retry"})).clicked(){
                    s.paused=false;
                    work=Some((id,Task::Refresh));
                    if !connected {s.status="Connecting".into();s.details.clear();}
                }
                if connected && ui.add_enabled(!s.busy,egui::Button::new("+ Session")).clicked(){
                    work=Some((id,Task::Create(None)));
                }
                if ui.button("Disconnect")
                    .on_hover_text("Stop monitoring and detach embedded tabs for this host. External terminals stay open.")
                    .clicked() {
                    if let Some(pending) = s.pending.take() { pending.abort(); }
                    s.generation += 1;
                    s.busy = false;
                    s.paused = true;
                    s.status = "Disconnected".into();
                    s.details.clear();
                    s.panes.clear();
                    s.alerts = Default::default();
                    self.text.clear();
                    self.tabs.retain(|tab| tab.server_id != id);
                }
                if !waiting && ui.button("Copy diagnostic command").clicked(){
                    ui.ctx().copy_text(format!("ssh -T -oRemoteCommand=none -oBatchMode=yes -oStrictHostKeyChecking=yes -- {} '{} list-sessions -F \"#{{session_id}}\"'",s.host.alias,s.host.base()));
                }
            });
            if !s.details.is_empty(){
                ui.push_id(id,|ui|ui.collapsing("Connection details",|ui|{
                    ui.weak("May include private server information. Only shown locally.");
                    ui.monospace(&s.details);
                }));
            }
            for p in &s.panes{
                let name=format!("{} · ${} @{} %{}",p.title,p.session,p.window,p.pane);
                if !name.to_lowercase().contains(&self.filter.to_lowercase()){continue;}
                ui.label(format!("{} {}", name,p.state()));
                ui.add_enabled_ui(!s.busy,|ui|ui.horizontal_wrapped(|ui|{
                    if ui.button("Preview").clicked(){work=Some((id,Task::Preview(p.clone())));}
                    if ui.button("+ Window").clicked(){work=Some((id,Task::Create(Some(p.clone()))));}
                    if ui.button("Open here").clicked(){
                        let label=format!("{host} · {} / ${}",p.server,p.session);
                        if let Some(i)=self.tabs.iter().position(|t|t.name==label){self.selected=Some(i);}
                        else if let Some(t)=Tab::open(id,label,&s.host,p,ui.ctx().clone()){
                            self.selected=Some(self.tabs.len());self.tabs.push(t);
                        }else{self.text="Could not open PTY".into();}
                    }
                    if ui.button("External").clicked() && terminal::external(&s.host,p,&self.terminal).is_err(){
                        self.text="Cannot launch terminal. Use Copy attach.".into();
                    }
                    if ui.button("Copy attach").clicked(){ui.ctx().copy_text(terminal::command(&s.host,p));}
                }));
            }
        }
        if let Some((id,task))=work{self.start(id,task,ui.ctx());}

    }
}
impl eframe::App for App{
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
        ctx.request_repaint_after(Duration::from_millis(500));
        while let Ok(r)=self.rx.try_recv(){
            let s=&mut self.servers[r.id];
            if r.generation != s.generation { continue; }
            s.pending = None;
            s.busy=false;
            s.details.clear();
            s.status=match r.rows{
                Ok(rows)=>{if s.alerts.update(&rows) && !self.quiet {alerts::notify();} s.panes=rows;"Online".into()}
                Err(e)=>{
                    s.panes.clear();
                    let (reason, details) = e.split_once('\n').unwrap_or((e.as_str(), ""));
                    s.details = details.to_owned();
                    s.paused = !matches!(reason, "No server" | "SSH timed out" | "SSH connection failed");
                    reason.to_owned()
                }
            };
            s.next=Instant::now()+Duration::from_secs(if self.mini||s.status!="Online"{10}else{3});
            if let Some(m)=r.message{self.text=m;}
        }
        for id in 0..self.servers.len(){
            let s=&self.servers[id];
            if s.pending.is_none()&&!s.paused&&s.next<=Instant::now(){self.start(id,Task::Poll,ctx);}
        }
        let before=self.selected;
        egui::CentralPanel::default().show(ctx,|ui|{
            ui.horizontal(|ui|{
                let count:usize=self.servers.iter().map(|s|s.panes.len()).sum();
                if ui.button(format!("MuxRoost · {count}")).clicked(){
                    self.mini=!self.mini;
                    self.text.clear();
                    ctx.send_viewport_cmd(Win::InnerSize(if self.mini{egui::vec2(210.,48.)}else{egui::vec2(610.,640.)}));
                }
                if ui.checkbox(&mut self.pinned,"Pin").changed(){
                    ctx.send_viewport_cmd(Win::WindowLevel(if self.pinned{egui::WindowLevel::AlwaysOnTop}else{egui::WindowLevel::Normal}));
                }
            });
            if self.mini{return;}
            ui.horizontal_wrapped(|ui|{
                if ui.selectable_label(self.selected.is_none(),"Sessions").clicked(){self.selected=None;}
                for (i,t) in self.tabs.iter().enumerate(){
                    if ui.selectable_label(self.selected==Some(i),&t.name).clicked(){self.selected=Some(i);}
                }
            });
            if let Some(i)=self.selected{
                if ui.button("Detach tab").clicked(){self.tabs.remove(i);self.selected=None;}
                else{self.tabs[i].show(ui,before==Some(i));}
            }else{egui::ScrollArea::vertical().show(ui,|ui|self.dashboard(ui));}
        });
    }
}
fn main()->eframe::Result<()>{
    eframe::run_native("MuxRoost",eframe::NativeOptions{
        viewport:egui::ViewportBuilder::default().with_inner_size([610.,640.]).with_active(false),
        ..Default::default()
    },Box::new(|cc|{
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        cc.egui_ctx.style_mut(|style|{style.spacing.item_spacing=egui::vec2(9.,8.);style.spacing.button_padding=egui::vec2(9.,5.);});
        Ok(Box::new(App::new()))
    }))
}
