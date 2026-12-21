//! easyPDF in the browser. Build: `cd apps/easypdf-web && trunk build --release`
//! (trunk generates the JS loader; no handwritten JS — plan/execution-plan.md §1).

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

// PLAN: apps/easypdf-web/Cargo.toml needs `craft = { workspace = true, features = ["host", "platform", "ui", "web-host"] }`; the manifest is not in this set's Files table.

#[cfg(any(target_arch = "wasm32", test))]
mod api;

#[cfg(target_arch = "wasm32")]
fn main() {
    use std::sync::Arc;

    use easypdf_ui_egui::{AppServices, EasyPdfApp};

    let options = eframe::WebOptions { renderer: eframe::Renderer::Glow, ..Default::default() };
    wasm_bindgen_futures::spawn_local(async move {
        let remote_preferences = fetch_tool_preferences().await.ok();
        let remote_connected = fetch_connected_snapshot().await.ok();
        let user_id = remote_connected.as_ref().map(|snapshot| snapshot.account.id).or_else(|| remote_preferences.as_ref().map(|value| value.4));
        // Only an authenticated identity may select and prune an account scope. A temporary
        // failure of both portal APIs is not proof of logout: deleting every scope here would
        // lose otherwise valid Recent files and preferences. Explicit logout remains the only
        // path that intentionally removes all easyPDF browser state.
        if let Some(id) = user_id {
            let account_scope = format!("user-{id}");
            if let Err(error) = easypdf_ui_egui::prune_browser_recent_scopes(Some(&account_scope)).await {
                eframe::web_sys::console::warn_1(&format!("easyPDF: could not remove another account's Recent cache: {error}").into());
            }
            let storage_key = format!("easypdf-user-{id}");
            if let Err(error) = prune_browser_account_storage(Some(&storage_key)) {
                eframe::web_sys::console::warn_1(&format!("easyPDF: could not remove another account's settings: {error}").into());
            }
        }
        let Some(canvas) = app_canvas() else { return };
        let started = eframe::WebRunner::new()
            .start(
                canvas,
                options,
                Box::new(move |cc| {
                    // `settings::open()` is a store over `craft::settings::LocalStorageFiles` on wasm32, with the former PrintCraft key migrated.
                    let settings = easypdf_ui_egui::settings::open_web(user_id);
                    install_runtime(cc, startup_lang(settings.get().behavior.language.as_deref()))?;
                    let ctx = cc.egui_ctx.clone();
                    let wake = craft::host::Wake::new(move || ctx.request_repaint());
                    // Files to open: a `?file=` download, the embedding page's `easypdf:open`, a drop.
                    let (intake, opens) = craft::platform::open::FileIntake::new(wake.clone());
                    // Picks read the browser's files, holding at most `MAX_OPEN_BYTES` until they are taken; saves go
                    // through the browser's save picker or download.
                    let limits = craft::platform::browser_files::PickLimits {
                        pending_bytes: usize::try_from(host::MAX_OPEN_BYTES).unwrap_or(usize::MAX),
                        ..craft::platform::browser_files::PickLimits::DEFAULT
                    };
                    let files = craft::platform::browser_files::BrowserFiles::new(move || wake.wake())
                        .limits(limits)
                        .page_saves(craft_web_host::files::page_save);
                    let app_host = craft::host::Host::builder(easypdf_ui_egui::APP_INFO)
                        .files(Arc::new(files))
                        .i18n(easypdf_ui_egui::i18n::host_catalogs())
                        .build();
                    let mut app = EasyPdfApp::with_host(Arc::new(app_host), AppServices::system(&cc.egui_ctx, intake));
                    app.session = std::mem::take(&mut app.session).with_wall_clock(
                        || (js_sys::Date::now() / 1000.0).floor() as i64,
                        // JavaScript reports minutes west of UTC; the session uses seconds east.
                        || (-js_sys::Date::new_0().get_timezone_offset() * 60.0) as i64,
                    );
                    app.apply_settings(settings.get());
                    let (storage_key, recent_scope) = app.configure_web_account(user_id);
                    // "printcraft": settings saved under the app's former name, PrintCraft.
                    if settings.get().product.is_none()
                        && let Some(json) = cc.storage.and_then(|storage| storage.get_string(&storage_key))
                    {
                        let (legacy, _) = easypdf_ui_egui::settings::import_json(&json);
                        app.apply_settings(&legacy);
                    }
                    if let Some((order, recommended, menu_order, csrf, _)) = remote_preferences.clone() {
                        let value = serde_json::json!({
                            "tool_order": order,
                            "recommended_tools": recommended,
                            "menu_tool_order": menu_order
                        });
                        app.restore_product(&value.to_string());
                        let order_csrf = csrf.clone();
                        app.tool_order_changed = Some(Box::new(move |order| {
                            let csrf = order_csrf.clone();
                            wasm_bindgen_futures::spawn_local(async move {
                                if let Err(error) = save_tool_preference(&csrf, "tool_order", &order).await {
                                    eframe::web_sys::console::error_1(&format!("easyPDF: could not synchronize tool order: {error}").into());
                                }
                            });
                        }));
                        let recommended_csrf = csrf.clone();
                        let menu_csrf = csrf.clone();
                        app.recommended_tools_changed = Some(Box::new(move |recommended| {
                            let csrf = recommended_csrf.clone();
                            wasm_bindgen_futures::spawn_local(async move {
                                if let Err(error) = save_tool_preference(&csrf, "recommended_tools", &recommended).await {
                                    eframe::web_sys::console::error_1(&format!("easyPDF: could not synchronize recommended tools: {error}").into());
                                }
                            });
                        }));
                        app.menu_tool_order_changed = Some(Box::new(move |order| {
                            let csrf = menu_csrf.clone();
                            wasm_bindgen_futures::spawn_local(async move {
                                if let Err(error) = save_tool_preference(&csrf, "menu_tool_order", &order).await {
                                    eframe::web_sys::console::error_1(&format!("easyPDF: could not synchronize menu tool order: {error}").into());
                                }
                            });
                        }));
                        let logout_csrf = csrf.clone();
                        let logout_storage_key = storage_key.clone();
                        let logout_recent_scope = recent_scope.clone();
                        app.web_logout = Some(Box::new(move || {
                            let csrf = logout_csrf.clone();
                            let storage_key = logout_storage_key.clone();
                            let recent_scope = logout_recent_scope.clone();
                            wasm_bindgen_futures::spawn_local(async move {
                                if let Err(error) = logout(&csrf, &storage_key, &recent_scope).await {
                                    eframe::web_sys::console::error_1(&format!("easyPDF: logout failed: {error}").into());
                                }
                            });
                        }));
                    }
                    if let Some(snapshot) = remote_connected.clone() {
                        let csrf = snapshot.csrf.clone().unwrap_or_default();
                        app.connected.seed_snapshot(snapshot);
                        let events = app.connected_events.clone();
                        let ctx = cc.egui_ctx.clone();
                        app.connected_command = Some(Box::new(move |command| {
                            let csrf = csrf.clone();
                            let events = events.clone();
                            let ctx = ctx.clone();
                            wasm_bindgen_futures::spawn_local(async move {
                                let event = send_connected_command(command, &csrf).await.unwrap_or_else(easypdf_ui_egui::connected::Event::Error);
                                match events.lock() {
                                    Ok(mut queue) => queue.push(event),
                                    Err(poisoned) => poisoned.into_inner().push(event),
                                }
                                ctx.request_repaint();
                            });
                        }));
                    }
                    if query_param("preferences").as_deref() == Some("account") {
                        app.preferences_page = true;
                        app.connected.tab = easypdf_ui_egui::connected::PreferencesTab::Account;
                    }
                    app.attach_settings(settings);
                    // `?file=<url>` opens a PDF from a URL (same-origin or CORS-enabled).
                    if let Some(url) = query_param("file") {
                        let opens = opens.clone();
                        let ctx = cc.egui_ctx.clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            let name = url.rsplit('/').next().unwrap_or("document.pdf").split('?').next().unwrap_or("document.pdf").to_string();
                            match fetch_bytes(&url).await {
                                Ok(bytes) => opens.open_bytes(name, Arc::from(bytes)),
                                Err(e) => {
                                    eframe::web_sys::console::error_1(&format!("easyPDF: could not fetch {url}: {e}").into());
                                    // Shown in the app too, not only in the console (#173).
                                    let text = easypdf_ui_egui::i18n::fmt(
                                        easypdf_ui_egui::i18n::t("Couldn't open {name}: {e}"),
                                        &[("name", &name), ("e", &e)],
                                    );
                                    let _ = craft::ui::notices::NoticeCenter::new().post(&ctx, &craft::ui::notices::PostedNotice::new(text), &[]);
                                }
                            }
                        });
                    }
                    // Host modes (`host` below, over `craft-web-host`): `?host=parent`, a
                    // same-origin page embedding easyPDF in an iframe (such as the Nextcloud
                    // app), or `data-host="page"` on the canvas, a host that runs the module in
                    // its own document.
                    if let Some(bridge) = app_canvas().as_ref().and_then(host::Bridge::connect) {
                        // `?author=`: the host's name for the user signs their comments,
                        // unless they chose a name in easyPDF (the web default is "Guest").
                        if let Some(author) = query_param("author").map(|a| a.trim().to_string()).filter(|a| !a.is_empty())
                            && app.comment_prefs.author == "Guest"
                        {
                            app.comment_prefs.author = author.chars().take(200).collect();
                        }
                        bridge.listen(opens.clone());
                        app.host_save = Some(bridge.save_fn());
                        app.host_dirty = Some(bridge.dirty_fn());
                        bridge.post_ready();
                    } else if query_param("host").as_deref() == Some("parent") {
                        eframe::web_sys::console::warn_1(
                            &"easyPDF: ?host=parent needs a framing page on the same origin; saves download instead".into(),
                        );
                    }
                    // `?control`: `window.easypdf`, the page's command API (`api`). Opt-in: the control
                    // channel keeps the accessibility tree of every frame.
                    if query_param("control").is_some() {
                        let (requests, receiver) = std::sync::mpsc::channel();
                        app.attach_control(craft::automation::ControlChannel::new(receiver));
                        api::install(requests);
                    }
                    Ok(Box::new(app))
                }),
            )
            .await;
        if let Err(e) = started {
            eframe::web_sys::console::error_1(&e);
            if let Some(bridge) = app_canvas().as_ref().and_then(host::Bridge::connect) {
                bridge.post_failed(&e.as_string().unwrap_or_else(|| format!("{e:?}")));
            }
        }
    });
}

/// The language the interface starts in: the saved preference, else the browser's.
#[cfg(target_arch = "wasm32")]
async fn logout(csrf: &str, storage_key: &str, recent_scope: &str) -> Result<(), String> {
    use eframe::wasm_bindgen::{JsCast, JsValue};
    let window = web_sys::window().ok_or("no window")?;
    let _ = easypdf_ui_egui::clear_browser_recent_scope(recent_scope).await;
    let _ = easypdf_ui_egui::prune_browser_recent_scopes(None).await;
    if let Some(storage) = window.local_storage().map_err(|error| format!("{error:?}"))? {
        let _ = storage.remove_item(storage_key);
        let _ = prune_storage(&storage, None);
    }
    let options = web_sys::RequestInit::new();
    options.set_method("POST");
    options.set_mode(web_sys::RequestMode::SameOrigin);
    let encoded = js_sys::encode_uri_component(csrf).as_string().ok_or("could not encode CSRF token")?;
    options.set_body(&JsValue::from_str(&format!("csrf={encoded}")));
    let request = web_sys::Request::new_with_str_and_init("/?action=logout", &options).map_err(|error| format!("{error:?}"))?;
    request.headers().set("Content-Type", "application/x-www-form-urlencoded").map_err(|error| format!("{error:?}"))?;
    let value = wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&request)).await.map_err(|error| format!("{error:?}"))?;
    let response: web_sys::Response = value.dyn_into().map_err(|_| "not a response")?;
    if !response.ok() {
        return Err(format!("HTTP {}", response.status()));
    }
    // eframe may persist one final frame while the asynchronous logout request is
    // in flight. Remove account-scoped state again immediately before leaving the
    // editor so that it cannot recreate the key cleared above.
    if let Some(storage) = window.local_storage().map_err(|error| format!("{error:?}"))? {
        let _ = storage.remove_item(storage_key);
        let _ = prune_storage(&storage, None);
    }
    // Leave the WebAssembly editor before the final cleanup. eframe persists a
    // last frame during page unload and could otherwise recreate the account key.
    // The same-origin cleanup page removes it after the editor is gone, then
    // redirects to the public home (and reports any failure there).
    let destination = "/logout-cleanup.php";
    window.location().set_href(destination).map_err(|error| format!("{error:?}"))
}

#[cfg(target_arch = "wasm32")]
fn prune_browser_account_storage(current_key: Option<&str>) -> Result<(), String> {
    let window = web_sys::window().ok_or("no window")?;
    if let Some(storage) = window.local_storage().map_err(|error| format!("{error:?}"))? {
        prune_storage(&storage, current_key)?;
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn prune_storage(storage: &web_sys::Storage, current_key: Option<&str>) -> Result<(), String> {
    let mut remove = Vec::new();
    for index in 0..storage.length().map_err(|error| format!("{error:?}"))? {
        let Some(key) = storage.key(index).map_err(|error| format!("{error:?}"))? else { continue };
        if (key.starts_with("easypdf-user-") || key.starts_with("easypdf-session-"))
            && !current_key.is_some_and(|k| key == k || key.strip_prefix(k).is_some_and(|tail| tail.starts_with('/')))
        {
            remove.push(key);
        }
    }
    for key in remove {
        storage.remove_item(&key).map_err(|error| format!("{error:?}"))?;
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
async fn fetch_tool_preferences() -> Result<(Option<Vec<String>>, Option<Vec<String>>, Option<Vec<String>>, String, u64), String> {
    use eframe::wasm_bindgen::JsCast;
    let window = web_sys::window().ok_or("no window")?;
    let value = wasm_bindgen_futures::JsFuture::from(window.fetch_with_str("/preferences.php")).await.map_err(|e| format!("{e:?}"))?;
    let response: web_sys::Response = value.dyn_into().map_err(|_| "not a response")?;
    if !response.ok() {
        return Err(format!("HTTP {}", response.status()));
    }
    let text = wasm_bindgen_futures::JsFuture::from(response.text().map_err(|e| format!("{e:?}"))?)
        .await
        .map_err(|e| format!("{e:?}"))?
        .as_string()
        .ok_or("preferences response was not text")?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let user_id = value.get("user_id").and_then(serde_json::Value::as_u64).ok_or("preferences response has no user ID")?;
    let csrf = value.get("csrf").and_then(serde_json::Value::as_str).ok_or("preferences response has no CSRF token")?.to_string();
    let order = value
        .get("tool_order")
        .filter(|value| !value.is_null())
        .map(|value| serde_json::from_value::<Vec<String>>(value.clone()).map_err(|e| e.to_string()))
        .transpose()?;
    let recommended = value
        .get("recommended_tools")
        .filter(|value| !value.is_null())
        .map(|value| serde_json::from_value::<Vec<String>>(value.clone()).map_err(|e| e.to_string()))
        .transpose()?;
    let menu_order = value
        .get("menu_tool_order")
        .filter(|value| !value.is_null())
        .map(|value| serde_json::from_value::<Vec<String>>(value.clone()).map_err(|e| e.to_string()))
        .transpose()?;
    Ok((order, recommended, menu_order, csrf, user_id))
}

#[cfg(target_arch = "wasm32")]
async fn save_tool_preference(csrf: &str, key: &str, values: &[String]) -> Result<(), String> {
    use eframe::wasm_bindgen::{JsCast, JsValue};
    let mut body = serde_json::Map::new();
    body.insert("csrf".into(), serde_json::Value::String(csrf.to_string()));
    body.insert(key.to_string(), serde_json::json!(values));
    let body = serde_json::Value::Object(body).to_string();
    let options = web_sys::RequestInit::new();
    options.set_method("POST");
    options.set_body(&JsValue::from_str(&body));
    options.set_mode(web_sys::RequestMode::SameOrigin);
    let request = web_sys::Request::new_with_str_and_init("/preferences.php", &options).map_err(|e| format!("{e:?}"))?;
    request.headers().set("Content-Type", "application/json").map_err(|e| format!("{e:?}"))?;
    let window = web_sys::window().ok_or("no window")?;
    let value = wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&request)).await.map_err(|e| format!("{e:?}"))?;
    let response: web_sys::Response = value.dyn_into().map_err(|_| "not a response")?;
    if response.ok() { Ok(()) } else { Err(format!("HTTP {}", response.status())) }
}

#[cfg(target_arch = "wasm32")]
async fn fetch_connected_snapshot() -> Result<easypdf_ui_egui::connected::Snapshot, String> {
    let value = app_api("snapshot", "GET", None).await?;
    serde_json::from_value(value.get("snapshot").cloned().ok_or("snapshot missing")?).map_err(|error| error.to_string())
}

#[cfg(target_arch = "wasm32")]
async fn app_api(action: &str, method: &str, body: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
    use eframe::wasm_bindgen::{JsCast, JsValue};
    let options = web_sys::RequestInit::new();
    options.set_method(method);
    options.set_mode(web_sys::RequestMode::SameOrigin);
    if let Some(body) = body {
        options.set_body(&JsValue::from_str(&body.to_string()));
    }
    let request =
        web_sys::Request::new_with_str_and_init(&format!("/app-api.php?action={action}"), &options).map_err(|error| format!("{error:?}"))?;
    request.headers().set("Content-Type", "application/json").map_err(|error| format!("{error:?}"))?;
    let window = web_sys::window().ok_or("no window")?;
    let value = wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&request)).await.map_err(|error| format!("{error:?}"))?;
    let response: web_sys::Response = value.dyn_into().map_err(|_| "not a response")?;
    let status = response.status();
    let text = wasm_bindgen_futures::JsFuture::from(response.text().map_err(|error| format!("{error:?}"))?)
        .await
        .map_err(|error| format!("{error:?}"))?
        .as_string()
        .ok_or("response was not text")?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    if !response.ok() {
        return Err(value.get("error").and_then(serde_json::Value::as_str).map_or_else(|| format!("HTTP {status}"), str::to_string));
    }
    Ok(value)
}

#[cfg(target_arch = "wasm32")]
async fn app_api_document(id: u64) -> Result<Vec<u8>, String> {
    use eframe::wasm_bindgen::JsCast;
    let options = web_sys::RequestInit::new();
    options.set_method("GET");
    options.set_mode(web_sys::RequestMode::SameOrigin);
    let request = web_sys::Request::new_with_str_and_init(&format!("/app-api.php?action=document-open&id={id}"), &options)
        .map_err(|error| format!("{error:?}"))?;
    let window = web_sys::window().ok_or("no window")?;
    let value = wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&request)).await.map_err(|error| format!("{error:?}"))?;
    let response: web_sys::Response = value.dyn_into().map_err(|_| "not a response")?;
    let status = response.status();
    let buffer = wasm_bindgen_futures::JsFuture::from(response.array_buffer().map_err(|error| format!("{error:?}"))?)
        .await
        .map_err(|error| format!("{error:?}"))?;
    let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
    if !response.ok() {
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| format!("HTTP {status}"))?;
        return Err(value.get("error").and_then(serde_json::Value::as_str).map_or_else(|| format!("HTTP {status}"), str::to_string));
    }
    if !bytes.starts_with(b"%PDF-") {
        return Err("The shared file is not a valid PDF.".into());
    }
    Ok(bytes)
}

#[cfg(target_arch = "wasm32")]
async fn send_connected_command(command: easypdf_ui_egui::connected::Command, csrf: &str) -> Result<easypdf_ui_egui::connected::Event, String> {
    use base64::Engine as _;
    use easypdf_ui_egui::connected::{AiTask, Command, Event, Snapshot};
    let task = |task| match task {
        AiTask::Summary => "summary",
        AiTask::Ask => "ask",
        AiTask::Translate => "translate",
    };
    if let Command::OpenSharedDocument { id, name } = &command {
        return Ok(Event::SharedDocumentLoaded { name: name.clone(), bytes: app_api_document(*id).await? });
    }
    let (action, mut body) = match command {
        Command::Connect { .. } | Command::Disconnect => return Err("The Web app already uses its signed-in account.".into()),
        Command::Refresh => {
            let snapshot = fetch_connected_snapshot().await?;
            return Ok(Event::Snapshot(snapshot));
        }
        Command::LoadCoverKit { id } => ("cover-load", serde_json::json!({"id": id})),
        Command::SaveCoverKit { name, make_default, front_name, front, back_name, back } => (
            "cover-save",
            serde_json::json!({
                "name": name, "make_default": make_default, "front_name": front_name,
                "front": front.map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes)),
                "back_name": back_name, "back": back.map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes)),
            }),
        ),
        Command::SetDefaultCover { id } => ("cover-default", serde_json::json!({"id": id})),
        Command::DeleteCover { id } => ("cover-delete", serde_json::json!({"id": id})),
        Command::DeleteCovers { ids } => ("cover-delete-many", serde_json::json!({"ids": ids})),
        Command::CreateUser { display_name, email, password, role, organization_id, organization_role } => (
            "user-create",
            serde_json::json!({"display_name": display_name, "email": email, "password": password, "role": role, "organization_id": organization_id, "organization_role": organization_role}),
        ),
        Command::UpdateUser { id, display_name, email, password, role, organization_id, approval_status } => (
            "user-update",
            serde_json::json!({"id": id, "display_name": display_name, "email": email, "password": password, "role": role, "organization_id": organization_id, "approval_status": approval_status}),
        ),
        Command::DeleteUsers { ids } => ("user-delete-many", serde_json::json!({"ids": ids})),
        Command::ToggleUser { id } => ("user-toggle", serde_json::json!({"id": id})),
        Command::SetUserApproval { id, status } => ("user-approval", serde_json::json!({"id": id, "status": status})),
        Command::CreateOrganization { name, slug } => ("organization-create", serde_json::json!({"name": name, "slug": slug})),
        Command::UpdateOrganization { id, name, slug, is_active } => {
            ("organization-update", serde_json::json!({"id": id, "name": name, "slug": slug, "is_active": is_active}))
        }
        Command::DeleteOrganization { id, delete_users } => ("organization-delete", serde_json::json!({"id": id, "delete_users": delete_users})),
        Command::ToggleOrganization { id } => ("organization-toggle", serde_json::json!({"id": id})),
        Command::SaveAi { provider, auth_mode, base_url, model, secret, shared_user_ids } => (
            "ai-save",
            serde_json::json!({"provider": provider, "auth_mode": auth_mode, "base_url": base_url, "model": model, "secret": secret, "shared_user_ids": shared_user_ids}),
        ),
        Command::SetAiSource { source } => ("ai-source", serde_json::json!({"source": source})),
        Command::LoadModels { source, provider, auth_mode, base_url, secret } => {
            ("ai-models", serde_json::json!({"source": source, "provider": provider, "auth_mode": auth_mode, "base_url": base_url, "secret": secret}))
        }
        Command::StartChatGptAuth => ("chatgpt-auth-start", serde_json::json!({})),
        Command::LocalChatGpt(_) => return Err("Local ChatGPT is available in the desktop app.".into()),
        Command::RunAi { task: ai_task, text, question, language } => {
            ("ai-run", serde_json::json!({"task": task(ai_task), "text": text, "question": question, "language": language}))
        }
        Command::ShareDocument { name, bytes, recipient_ids } => (
            "document-share",
            serde_json::json!({
                "name": name,
                "document": base64::engine::general_purpose::STANDARD.encode(bytes),
                "recipient_ids": recipient_ids,
            }),
        ),
        Command::OpenSharedDocument { .. } => return Err("Invalid connected command.".into()),
        Command::MarkNotificationRead { id } => ("notification-read", serde_json::json!({"id": id})),
        Command::MarkAllNotificationsRead => ("notifications-read-all", serde_json::json!({})),
    };
    body["csrf"] = serde_json::Value::String(csrf.to_string());
    let value = app_api(action, "POST", Some(body)).await?;
    match action {
        "cover-load" => Ok(Event::CoverKitLoaded {
            id: value.get("id").and_then(serde_json::Value::as_u64).ok_or("cover id missing")?,
            front_name: value.get("front_name").and_then(serde_json::Value::as_str).map(str::to_string),
            front: value
                .get("front")
                .and_then(serde_json::Value::as_str)
                .map(|encoded| base64::engine::general_purpose::STANDARD.decode(encoded).map_err(|error| error.to_string()))
                .transpose()?,
            back_name: value.get("back_name").and_then(serde_json::Value::as_str).map(str::to_string),
            back: value
                .get("back")
                .and_then(serde_json::Value::as_str)
                .map(|encoded| base64::engine::general_purpose::STANDARD.decode(encoded).map_err(|error| error.to_string()))
                .transpose()?,
        }),
        "ai-models" => {
            Ok(Event::Models(serde_json::from_value(value.get("models").cloned().ok_or("models missing")?).map_err(|error| error.to_string())?))
        }
        "ai-run" => Ok(Event::AiResult(value.get("result").and_then(serde_json::Value::as_str).ok_or("AI result missing")?.to_string())),
        "chatgpt-auth-start" => {
            Ok(Event::OpenUrl(value.get("url").and_then(serde_json::Value::as_str).ok_or("authorization URL missing")?.to_string()))
        }
        "organization-create" => Ok(Event::OrganizationCreated {
            message: value.get("message").and_then(serde_json::Value::as_str).unwrap_or("Saved").to_string(),
            snapshot: value.get("snapshot").cloned().map(serde_json::from_value::<Snapshot>).transpose().map_err(|error| error.to_string())?,
        }),
        _ => Ok(Event::Saved {
            message: value.get("message").and_then(serde_json::Value::as_str).unwrap_or("Saved").to_string(),
            snapshot: value.get("snapshot").cloned().map(serde_json::from_value::<Snapshot>).transpose().map_err(|error| error.to_string())?,
        }),
    }
}

#[cfg(target_arch = "wasm32")]
fn startup_lang(saved: Option<&str>) -> easypdf_ui_egui::i18n::Lang {
    use easypdf_ui_egui::i18n::{AUTO, Lang, normalize_pref};
    Lang::from_pref(saved.and_then(normalize_pref).unwrap_or(AUTO))
}

/// Installs the framework runtime on eframe's context, with the interface fonts of `lang`. Once
/// per context, before the app is built. The browser draws the page's frame and opens no OS
/// windows, so the spec names no frame and no app id.
#[cfg(target_arch = "wasm32")]
fn install_runtime(cc: &eframe::CreationContext<'_>, lang: easypdf_ui_egui::i18n::Lang) -> Result<(), String> {
    use craft::host::target::ShellInfo;
    use craft::ui::InstallSpec;
    let ctx = cc.egui_ctx.clone();
    let system = craft::ui::runtime::env::SystemReader::start(move || ctx.request_repaint());
    let spec = InstallSpec::new(ShellInfo::default(), std::sync::Arc::new(craft::window::system::SystemWindows)).system(system);
    craft::ui::shell::embed::install(&cc.egui_ctx, spec, &easypdf_ui_egui::fonts::ui_fonts(lang))
        .map(drop)
        .map_err(|error| format!("the runtime could not be installed: {error}"))
}

#[cfg(target_arch = "wasm32")]
fn query_param(key: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search).ok()?.get(key)
}

#[cfg(target_arch = "wasm32")]
async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    use eframe::wasm_bindgen::JsCast;
    let window = web_sys::window().ok_or("no window")?;
    let resp = wasm_bindgen_futures::JsFuture::from(window.fetch_with_str(url)).await.map_err(|e| format!("{e:?}"))?;
    let resp: web_sys::Response = resp.dyn_into().map_err(|_| "not a response")?;
    if !resp.ok() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let buf = wasm_bindgen_futures::JsFuture::from(resp.array_buffer().map_err(|e| format!("{e:?}"))?).await.map_err(|e| format!("{e:?}"))?;
    Ok(js_sys::Uint8Array::new(&buf).to_vec())
}

/// The app's canvas: the one element `index.html` and every embedding page must provide, with
/// the id the app looks up.
#[cfg(target_arch = "wasm32")]
fn app_canvas() -> Option<web_sys::HtmlCanvasElement> {
    use eframe::wasm_bindgen::JsCast;
    web_sys::window()?.document()?.get_element_by_id("easypdf").and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
}

/// Host modes: how the page embedding easyPDF passes files in and takes saves back. The messages
/// and the two transports are `craft-web-host`'s (storytold/craft-libs), the same contract as the
/// other Craft apps' bridges, with the `easypdf:` prefix. This module is easyPDF's part of it.
///
/// - `?host=parent` is the `postMessage` bridge for a same-origin page that embeds easyPDF in an
///   iframe (such as the Nextcloud app). With a parent on another origin there is no bridge: the
///   app runs as if unframed and saves download (#2167). `data-host="page"` on the app's canvas
///   is for a host that loads the module into its own document, with no iframe: the same messages
///   travel as DOM `CustomEvent`s on that canvas. `?host=parent` wins when both are present.
/// - `easypdf:ready` once the app is listening; send files now. easyPDF reads bytes, so it
///   says `file: false` and a host sends `bytes`.
/// - `easypdf:open` (from the host): `{ name, bytes }` holding a PDF. It opens in a tab, like a
///   `?file=` URL; a file over [`host::MAX_OPEN_BYTES`] is refused before it is copied.
/// - `easypdf:save` (to the host): `{ name, saveAs, bytes }` when the user saves through the
///   connected bridge. The host stores the file and reports its own errors.
/// - `easypdf:dirty` whenever unsaved work appears or goes away, `easypdf:failed` when the app
///   couldn't start.
#[cfg(target_arch = "wasm32")]
mod host {
    use std::rc::Rc;
    use std::sync::Arc;

    use craft::platform::open::IntakeSender;
    use craft_web_host::web::{FileData, Host, Message};

    /// The app id in the host messages (`easypdf:ready`).
    const APP: &str = "easypdf";

    /// The name a file gets when the host sent none (the crate says `document` for a blank name).
    const DEFAULT_NAME: &str = "document.pdf";

    /// The largest file the host may hand over to open, checked before it is copied (the app's own readers have their own limits).
    pub(super) const MAX_OPEN_BYTES: u64 = 512 << 20;

    #[derive(Clone)]
    pub struct Bridge {
        host: Rc<Host>,
    }

    impl Bridge {
        /// The bridge for this page, or `None` when easyPDF isn't hosted: no `?host=parent` and
        /// no `data-host="page"` on the canvas, an unframed `?host=parent` page, or a parent on
        /// another origin (messages only go to this origin, so the browser would drop every save
        /// without an error while the document showed as saved, #2167).
        pub fn connect(canvas: &web_sys::HtmlCanvasElement) -> Option<Self> {
            Some(Self { host: Rc::new(Host::connect(APP, canvas)?) })
        }

        pub fn post_ready(&self) {
            let _ = self.host.post_ready(env!("CARGO_PKG_VERSION"), false);
        }

        /// The app couldn't start (no WebGL, for example): let the host say so.
        pub fn post_failed(&self, error: &str) {
            let _ = self.host.post_failed(error, None);
        }

        /// Hear `easypdf:open` and hand the file to the app's intake, like a `?file=` download.
        pub fn listen(&self, opens: IntakeSender) {
            self.host.listen(move |message| {
                if let Message::Open { name, data } = message {
                    queue_open(&name, &data, &opens);
                }
            });
        }

        pub fn save_fn(&self) -> easypdf_ui_egui::HostSaveFn {
            let host = self.host.clone();
            Box::new(move |name, bytes, save_as| host.post_save(name, bytes, None, save_as))
        }

        pub fn dirty_fn(&self) -> easypdf_ui_egui::HostDirtyFn {
            let host = self.host.clone();
            // A host starts out clean: the first report is a change only when it is dirty.
            let mut last = false;
            Box::new(move |dirty: bool| {
                if dirty != last {
                    last = dirty;
                    host.post_dirty(dirty);
                }
            })
        }
    }

    /// The `easypdf:open` payload, `{ name, bytes }` where `bytes` holds a PDF: hand it to the
    /// intake, which wakes the app. The crate has cleaned the name (and cut it to 255
    /// characters); a blank one comes as `document` and becomes `document.pdf`.
    fn queue_open(name: &str, data: &FileData, opens: &IntakeSender) {
        let name = if name == "document" { DEFAULT_NAME } else { name }.to_string();
        let FileData::Bytes(view) = data else {
            eframe::web_sys::console::warn_1(&format!("easyPDF: host file {name} came as a File; easyPDF reads bytes only; not opened").into());
            return;
        };
        // A file from the host is untrusted input: refuse an oversized one before copying it into the app's memory.
        if data.size() > MAX_OPEN_BYTES as f64 {
            eframe::web_sys::console::warn_1(
                &format!("easyPDF: host file is {} bytes, over the {} MiB host open limit; not opened", data.size(), MAX_OPEN_BYTES >> 20).into(),
            );
            return;
        }
        opens.open_bytes(name, Arc::from(view.to_vec()));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("easypdf-web targets wasm32: run `trunk serve` or `trunk build --release` in apps/easypdf-web");
}
