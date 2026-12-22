mod alerts;
mod remote;
mod terminal;
use eframe::egui::{self,ViewportCommand as Win};
use remote::{Config,Host,Pane,valid};
use std::{sync::mpsc, time::{Instant,Duration}};
use terminal::Tab;

struct Server {
    alerts:alerts::Alerts, host: Host, panes: Vec<Pane>, status:String, next:Instant, busy:bool, paused:bool,
}
enum Task { Poll, Preview(Pane), Create(Option<Pane>) }
struct Reply { id:usize, rows:Result<Vec<Pane>,String>, message:Option<String> }
struct App {
    runtime:tokio::runtime::Runtime, tx:mpsc::Sender<Reply>, rx:mpsc::Receiver<Reply>,
    servers:Vec<Server>, terminal:String, text:String, alias:String, filter:String,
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
            terminal:config.terminal.unwrap_or_else(||"xterm".into()),text,alias:String::new(),filter:String::new(),
            quiet:true,pinned:false,mini:false,tabs:vec![],selected:None};
        for h in config.hosts{app.add(h);}
        app
    }
    fn add(&mut self,host:Host){
        if !valid(&host.alias) || host.socket.as_deref().is_some_and(|s|!valid(s)){
            self.text="Use a simple SSH alias and socket name.".into();return;
        }
        if self.servers.iter().any(|s|s.host.alias==host.alias && s.host.socket==host.socket){return;}
        self.servers.push(Server{alerts:Default::default(),host,panes:vec![],status:"Connecting".into(),next:Instant::now(),busy:false,paused:false});
    }
    fn start(&mut self,id:usize,task:Task,ctx:&egui::Context){
        let s=&mut self.servers[id];
        if s.busy{return;}
        s.busy=true;
        let h=s.host.clone();
        let tx=self.tx.clone();
        let ctx=ctx.clone();
        self.runtime.spawn(async move{
            let mut rows=h.list().await;
            let mut message=None;
            let target=match &task{Task::Preview(p)|Task::Create(Some(p))=>Some(p),_=>None};
            if target.is_some_and(|p|!rows.as_ref().is_ok_and(|v|v.contains(p))){
                message=Some("Target changed. Select again.".into());
            }else{
                match task{
                    Task::Poll=>{},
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
            let _=tx.send(Reply{id,rows,message});
            ctx.request_repaint();
        });
    }
    fn dashboard(&mut self,ui:&mut egui::Ui){
        ui.horizontal(|ui|{
            ui.checkbox(&mut self.quiet, "Quiet");ui.label("SSH");
            ui.add(egui::TextEdit::singleline(&mut self.alias).hint_text("Trusted alias").desired_width(120.));
            if ui.button("Connect").clicked(){let alias=std::mem::take(&mut self.alias); self.add(Host{alias,socket:None});}
        });
        ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Filter sessions"));
        let mut work=None;
        for (id,s) in self.servers.iter_mut().enumerate(){
            ui.separator();
            let host=format!("{} / {}",s.host.alias,s.host.socket.as_deref().unwrap_or("default"));
            ui.strong(&host);
            ui.horizontal_wrapped(|ui|{
                ui.label(&s.status);
                if s.busy{ui.spinner();}else{
                    if ui.button("Reconnect").clicked(){s.paused=false;s.next=Instant::now();}
                    if matches!(s.status.as_str(),"Online"|"No server") && ui.button("+ Session").clicked(){
                        work=Some((id,Task::Create(None)));
                    }
                }
            });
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
                        else if let Some(t)=Tab::open(label,&s.host,p,ui.ctx().clone()){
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
        if !self.text.is_empty(){ui.separator();if ui.button("Clear preview").clicked(){self.text.clear();}ui.monospace(&self.text);}
    }
}
impl eframe::App for App{
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
        ctx.request_repaint_after(Duration::from_millis(500));
        while let Ok(r)=self.rx.try_recv(){
            let s=&mut self.servers[r.id];s.busy=false;
            s.status=match r.rows{
                Ok(rows)=>{if s.alerts.update(&rows) && !self.quiet {alerts::notify();} s.panes=rows;"Online".into()}
                Err(e)=>{s.panes.clear();s.paused=e.starts_with("Check SSH");self.text.clear();e}
            };
            s.next=Instant::now()+Duration::from_secs(if self.mini||s.status!="Online"{10}else{3});
            if let Some(m)=r.message{self.text=m;}
        }
        for id in 0..self.servers.len(){
            let s=&self.servers[id];
            if !s.busy&&!s.paused&&s.next<=Instant::now(){self.start(id,Task::Poll,ctx);}
        }
        let before=self.selected;
        egui::CentralPanel::default().show(ctx,|ui|{
            ui.horizontal(|ui|{
                let count:usize=self.servers.iter().map(|s|s.panes.len()).sum();
                if ui.button(format!("MuxRoost · {count}")).clicked(){
                    self.mini=!self.mini;
                    self.text.clear();
                    ctx.send_viewport_cmd(Win::InnerSize(if self.mini{egui::vec2(210.,48.)}else{egui::vec2(540.,580.)}));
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
        viewport:egui::ViewportBuilder::default().with_inner_size([540.,580.]).with_active(false),
        ..Default::default()
    },Box::new(|_|Ok(Box::new(App::new()))))
}
