//! Actions for every registry command id, key binding of every preset, and the handlers that are not
//! the Workspace's own methods (plan 3, Task 2).
use org_export::Format;
use crate::panes::{Resize, SplitDir};
use crate::search_ui::SearchSource;
use crate::workspace::Workspace;
use gpui_kit::*;
use std::rc::Rc;

actions!(
    app,
    [
        #[action(name = "settings")]
        Settings,
        #[action(name = "quit")]
        Quit,
        #[action(name = "about")]
        About,
        #[action(name = "describe_bindings")]
        DescribeBindings,
        #[action(name = "toggle_sidebar")]
        ToggleSidebar,
        #[action(name = "toggle_menu_bar")]
        ToggleMenuBar,
        #[action(name = "motion_reduce_toggle")]
        MotionReduceToggle,
        #[action(name = "toggle_sidebar_view")]
        ToggleSidebarView,
        #[action(name = "menu_bar_open")]
        MenuBarOpen,
        #[action(name = "menu_file")]
        MenuFile,
        #[action(name = "menu_edit")]
        MenuEdit,
        #[action(name = "menu_view")]
        MenuView,
        #[action(name = "menu_go")]
        MenuGo,
        #[action(name = "menu_help")]
        MenuHelp,
        // Placeholders until the saving tasks (14a-16) replace the handlers.
        #[action(name = "save")]
        Save,
        #[action(name = "reveal_in_file_manager")]
        RevealInFileManager,
        #[action(name = "icon_and_colour")]
        IconAndColour,
        #[action(name = "heading_icon_and_colour")]
        HeadingIconAndColour,
        #[action(name = "save_anyway")]
        SaveAnyway,
        #[action(name = "keep_mine")]
        KeepMine,
        #[action(name = "take_theirs")]
        TakeTheirs,
        #[action(name = "show_both")]
        ShowBoth,
        #[action(name = "close_file")]
        CloseFile,
        #[action(name = "move_file")]
        MoveFile,
        #[action(name = "links_to_moved")]
        LinksToMoved,
        // Plan 7: placeholders until Tasks 9-14 own the behaviour.
        #[action(name = "agenda")]
        OpenAgenda,
        #[action(name = "agenda_week")]
        OpenAgendaWeek,
        #[action(name = "todo_list")]
        OpenTodoList,
        #[action(name = "tags_view")]
        OpenTagsView,
        #[action(name = "capture")]
        OpenCapture,
        #[action(name = "capture_select")]
        OpenCaptureSelect,
        // Plan 11: stubs until Tasks 9-10h own the behaviour.
        #[action(name = "export_preview")]
        ExportPreview,
        #[action(name = "export_markdown")]
        ExportMarkdown,
        #[action(name = "export_html")]
        ExportHtml,
        #[action(name = "export_pdf")]
        ExportPdf,
        #[action(name = "export_docx")]
        ExportDocx,
        #[action(name = "export_epub")]
        ExportEpub,
        #[action(name = "export_pin_template")]
        ExportPinTemplate,
        #[action(name = "new_from_template")]
        NewFromTemplate,
        #[action(name = "sample_documents")]
        SampleDocuments,
    ]
);

/// Actions of namespace `file` (manual reload and folder refresh).
pub mod file {
    use gpui_kit::*;
    actions!(
    file,
    [
        #[action(name = "reload")]
        Reload,
        #[action(name = "refresh_folder")]
        RefreshFolder,
    ]
    );
}

/// Actions of namespace `org` (heading tags, properties, archiving, and clocking).
pub mod org {
    use gpui_kit::*;
    actions!(
    org,
    [
        #[action(name = "set_tags")]
        SetTags,
        #[action(name = "set_property")]
        SetProperty,
        #[action(name = "delete_property")]
        DeleteProperty,
        #[action(name = "archive_subtree")]
        ArchiveSubtree,
        #[action(name = "clock_in")]
        ClockIn,
        #[action(name = "clock_out")]
        ClockOut,
        #[action(name = "clock_cancel")]
        ClockCancel,
    ]
    );
}

/// Actions of namespace `capture` (the capture panel's commands; Task 9b+ owns the behaviour).
pub mod capture {
    use gpui_kit::*;
    actions!(
    capture,
    [
        #[action(name = "finalize")]
        Finalize,
        #[action(name = "refile")]
        Refile,
        #[action(name = "abort")]
        Abort,
    ]
    );
}

/// Actions of namespace `quick` (the quick-capture window's keys; rows in `en-ext`).
pub mod quick {
    use gpui_kit::*;
    actions!(
    quick,
    [
        #[action(name = "hide")]
        Hide,
        #[action(name = "expand")]
        Expand,
        #[action(name = "template")]
        Template,
    ]
    );
}

/// Actions of namespace `agenda` (the Agenda tab's single keys; Tasks 11-14 own the behaviour).
pub mod agenda {
    use gpui_kit::*;
    actions!(
    agenda,
    [
        #[action(name = "jump")]
        Jump,
        #[action(name = "jump_other")]
        JumpOther,
        #[action(name = "todo")]
        Todo,
        #[action(name = "forward")]
        Forward,
        #[action(name = "back")]
        Back,
        #[action(name = "today")]
        Today,
        #[action(name = "day")]
        Day,
        #[action(name = "week")]
        Week,
        #[action(name = "month")]
        Month,
        #[action(name = "refresh")]
        Refresh,
        #[action(name = "filter")]
        Filter,
        #[action(name = "clear_filter")]
        ClearFilter,
        #[action(name = "next")]
        Next,
        #[action(name = "previous")]
        Previous,
        #[action(name = "close")]
        Close,
    ]
    );
}

/// Actions of namespace `preview` (the export reader's keys; Tasks 10b-10h own the behaviour).
pub mod preview {
    use gpui_kit::*;
    actions!(
    preview,
    [
        #[action(name = "template_pick")]
        TemplatePick,
        #[action(name = "export")]
        Export,
        #[action(name = "format_next")]
        FormatNext,
        #[action(name = "contents")]
        Contents,
        #[action(name = "jump_to_source")]
        JumpToSource,
        #[action(name = "zoom_in")]
        ZoomIn,
        #[action(name = "zoom_out")]
        ZoomOut,
        #[action(name = "zoom_width")]
        ZoomWidth,
        #[action(name = "zoom_page")]
        ZoomPage,
        #[action(name = "page_down")]
        PageDown,
        #[action(name = "page_up")]
        PageUp,
        #[action(name = "first_page")]
        FirstPage,
        #[action(name = "last_page")]
        LastPage,
        #[action(name = "close")]
        Close,
    ]
    );
}

/// Actions of namespace `find` (the find bar's rows; handled from the find bar's task on).
pub mod find {
    use gpui_kit::*;
    actions!(
    find,
    [
        #[action(name = "next")]
        Next,
        #[action(name = "prev")]
        Prev,
        #[action(name = "accept")]
        Accept,
        #[action(name = "cancel")]
        Cancel,
    ]
    );
}

/// Actions of namespace `todo` (the fast-selection popup's rows).
pub mod todo {
    use gpui_kit::*;
    actions!(
    todo,
    [
        #[action(name = "clear")]
        Clear,
        #[action(name = "cancel")]
        Cancel,
    ]
    );
}

/// Actions of namespace `settings` (the Settings page's scrolling).
pub mod settings {
    use gpui_kit::*;
    actions!(
    settings,
    [
        #[action(name = "page_down")]
        PageDown,
        #[action(name = "page_up")]
        PageUp,
    ]
    );
}

/// Actions of namespace `pane` (plan 10; Tasks 6, 9 and 10 add the handlers still missing).
pub mod pane {
    use gpui_kit::*;
    actions!(
    pane,
    [
        #[action(name = "split_below")]
        SplitBelow,
        #[action(name = "split_right")]
        SplitRight,
        #[action(name = "delete")]
        Delete,
        #[action(name = "only")]
        Only,
        #[action(name = "other")]
        Other,
        #[action(name = "find_file_other")]
        FindFileOther,
        #[action(name = "switch_buffer_other")]
        SwitchBufferOther,
        #[action(name = "enlarge")]
        Enlarge,
        #[action(name = "enlarge_h")]
        EnlargeH,
        #[action(name = "shrink_h")]
        ShrinkH,
        #[action(name = "balance")]
        Balance,
        #[action(name = "outline")]
        Outline,
        #[action(name = "agenda")]
        Agenda,
    ]
    );
}

/// Actions of namespace `search`.
pub mod search {
    use gpui_kit::*;
    actions!(
    search,
    [
        #[action(name = "text")]
        Text,
        #[action(name = "headings")]
        Headings,
        #[action(name = "files")]
        Files,
        // Declared; part B adds the handlers.
        #[action(name = "next")]
        Next,
        #[action(name = "prev")]
        Prev,
        #[action(name = "open")]
        Open,
        #[action(name = "close")]
        Close,
        #[action(name = "next_source")]
        NextSource,
        #[action(name = "prev_source")]
        PrevSource,
    ]
    );
}

/// Actions of namespace `mb`.
pub mod mb {
    use gpui_kit::*;
    actions!(
    mb,
    [
        #[action(name = "execute_command")]
        ExecuteCommand,
        #[action(name = "switch_buffer")]
        SwitchBuffer,
        #[action(name = "find_file")]
        FindFile,
        #[action(name = "open_folder")]
        OpenFolder,
        #[action(name = "consult_line")]
        ConsultLine,
        #[action(name = "consult_outline")]
        ConsultOutline,
        #[action(name = "load_theme")]
        LoadTheme,
        #[action(name = "describe_key")]
        DescribeKey,
        #[action(name = "describe_command")]
        DescribeCommand,
        #[action(name = "customize_variable")]
        CustomizeVariable,
        // Declared; part B adds the handlers.
        #[action(name = "next")]
        Next,
        #[action(name = "prev")]
        Prev,
        #[action(name = "page_down")]
        PageDown,
        #[action(name = "page_up")]
        PageUp,
        #[action(name = "first")]
        First,
        #[action(name = "last")]
        Last,
        #[action(name = "insert")]
        Insert,
        #[action(name = "accept")]
        Accept,
        #[action(name = "accept_input")]
        AcceptInput,
        #[action(name = "quit")]
        Quit,
        #[action(name = "history_prev")]
        HistoryPrev,
        #[action(name = "history_next")]
        HistoryNext,
        #[action(name = "embark_act")]
        EmbarkAct,
        #[action(name = "embark_collect")]
        EmbarkCollect,
        #[action(name = "backspace")]
        Backspace,
    ]
    );
}

/// Binds every row of every preset except the `editor::` ones (en-editor binds those) by command id, with the
/// context predicate `"<tag> > <context>"`. The keymap is never cleared; the Workspace's outer node carries the
/// active preset's tag, so only that preset's rows match.
pub fn bind_all(cx: &mut App) {
    let mut out = Vec::new();
    for p in en_ext::Preset::ALL {
        for b in en_ext::bindings(p).iter().filter(|b| !b.command.starts_with("editor::")) {
            let action = match cx.build_action(b.command, None) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("en-app: no action for {}: {e}", b.command);
                    continue;
                }
            };
            let pred = format!("{} > {}", p.tag(), b.context);
            let ctx = match KeyBindingContextPredicate::parse(&pred) {
                Ok(c) => Rc::new(c),
                Err(e) => {
                    eprintln!("en-app: bad context {pred:?}: {e}");
                    continue;
                }
            };
            match KeyBinding::load(b.keys, action, Some(ctx), false, None, cx) {
                Ok(k) => out.push(k),
                Err(e) => eprintln!("en-app: bad keys {:?}: {e}", b.keys),
            }
        }
    }
    cx.bind_keys(out);
}

/// Registers the handlers of the commands the Workspace has no method of its own for: `app::quit` and `app::about`.
pub fn register(mut el: Div, cx: &mut Context<Workspace>) -> Div {
    el = el.on_action(cx.listener(|w, _: &mb::ExecuteCommand, window, cx| crate::mb_commands::execute_command(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &mb::ConsultLine, window, cx| crate::mb_commands::consult_line(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &mb::ConsultOutline, window, cx| crate::mb_commands::consult_outline(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &mb::FindFile, window, cx| crate::mb_commands::find_file(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &mb::OpenFolder, window, cx| crate::mb_commands::open_folder(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &mb::SwitchBuffer, window, cx| crate::mb_commands::switch_buffer(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &mb::LoadTheme, window, cx| crate::mb_commands::load_theme(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &mb::DescribeKey, _, cx| crate::mb_commands::describe_key(w, cx)));
    el = el.on_action(cx.listener(|w, _: &mb::DescribeCommand, window, cx| crate::mb_commands::describe_command(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &mb::CustomizeVariable, window, cx| crate::mb_commands::customize_variable(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &search::Text, window, cx| w.open_search(SearchSource::Text, window, cx)));
    el = el.on_action(cx.listener(|w, _: &search::Headings, window, cx| w.open_search(SearchSource::Headings, window, cx)));
    el = el.on_action(cx.listener(|w, _: &search::Files, window, cx| w.open_search(SearchSource::Files, window, cx)));
    el = el.on_action(cx.listener(|w, _: &pane::SplitBelow, window, cx| w.split_pane(SplitDir::Below, window, cx)));
    el = el.on_action(cx.listener(|w, _: &pane::SplitRight, window, cx| w.split_pane(SplitDir::Right, window, cx)));
    el = el.on_action(cx.listener(|w, _: &pane::Delete, window, cx| w.delete_pane(window, cx)));
    el = el.on_action(cx.listener(|w, _: &pane::Only, window, cx| w.only_pane(window, cx)));
    el = el.on_action(cx.listener(|w, _: &pane::Other, window, cx| w.other_pane(window, cx)));
    el = el.on_action(cx.listener(|w, _: &pane::FindFileOther, window, cx| crate::mb_commands::find_file_other(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &pane::SwitchBufferOther, window, cx| crate::mb_commands::switch_buffer_other(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &pane::Enlarge, window, cx| w.resize_pane(Resize::Taller, window, cx)));
    el = el.on_action(cx.listener(|w, _: &pane::EnlargeH, window, cx| w.resize_pane(Resize::Wider, window, cx)));
    el = el.on_action(cx.listener(|w, _: &pane::ShrinkH, window, cx| w.resize_pane(Resize::Narrower, window, cx)));
    el = el.on_action(cx.listener(|w, _: &pane::Balance, window, cx| w.resize_pane(Resize::Balance, window, cx)));
    el = el.on_action(cx.listener(|w, _: &pane::Outline, window, cx| w.toggle_outline_pane(window, cx)));
    el = el.on_action(cx.listener(|w, _: &pane::Agenda, window, cx| w.agenda_pane(window, cx)));
    use en_ext::Menu;
    el = el.on_action(cx.listener(|w, _: &MenuBarOpen, window, cx| w.open_menu(Some(Menu::File), window, cx)));
    el = el.on_action(cx.listener(|w, _: &MenuFile, window, cx| w.open_menu(Some(Menu::File), window, cx)));
    el = el.on_action(cx.listener(|w, _: &MenuEdit, window, cx| w.open_menu(Some(Menu::Edit), window, cx)));
    el = el.on_action(cx.listener(|w, _: &MenuView, window, cx| w.open_menu(Some(Menu::View), window, cx)));
    el = el.on_action(cx.listener(|w, _: &MenuGo, window, cx| w.open_menu(Some(Menu::Go), window, cx)));
    el = el.on_action(cx.listener(|w, _: &MenuHelp, window, cx| w.open_menu(Some(Menu::Help), window, cx)));
    el = el.on_action(cx.listener(|w, _: &ToggleMenuBar, _, cx| w.toggle_menu_bar(cx)));
    el = el.on_action(cx.listener(|w, _: &MotionReduceToggle, _, cx| w.toggle_motion_reduce(cx)));
    el = el.on_action(cx.listener(|w, _: &ToggleSidebar, _, cx| w.toggle_sidebar(cx)));
    el = el.on_action(cx.listener(|w, _: &ToggleSidebarView, _, cx| w.toggle_sidebar_view(cx)));
    el = el.on_action(cx.listener(|w, _: &Settings, window, cx| w.open_settings(None, window, cx)));
    el = el.on_action(cx.listener(|w, _: &DescribeBindings, window, cx| {
        w.open_settings(Some(crate::settings_page::Section::Keys), window, cx)
    }));
    el = el.on_action(cx.listener(|w, _: &Quit, window, cx| {
        w.quit_or_close(crate::saving::Finish::App, window, cx);
    }));
    el = el.on_action(cx.listener(|w, _: &Save, window, cx| {
        // In the capture panel the save key files the capture; the tab underneath is never saved from there.
        if w.capture_focused(window, cx) {
            w.capture_finalize(window, cx);
        } else {
            w.save_active(crate::saving::Why::Command, cx);
        }
    }));
    el = el.on_action(cx.listener(|w, _: &file::Reload, _, cx| w.reload_active(cx)));
    el = el.on_action(cx.listener(|w, _: &file::RefreshFolder, _, cx| w.refresh_folder_command(cx)));
    el = el.on_action(cx.listener(|w, _: &org::SetTags, window, cx| w.org_set_tags(window, cx)));
    el = el.on_action(cx.listener(|w, _: &org::SetProperty, window, cx| w.org_set_property(window, cx)));
    el = el.on_action(cx.listener(|w, _: &org::DeleteProperty, window, cx| w.org_delete_property(window, cx)));
    el = el.on_action(cx.listener(|w, _: &org::ArchiveSubtree, _, cx| {
        w.org_archive_subtree(cx).detach();
    }));
    el = el.on_action(cx.listener(|w, _: &org::ClockIn, _, cx| w.org_clock_in(cx)));
    el = el.on_action(cx.listener(|w, _: &org::ClockOut, _, cx| w.org_clock_out(cx)));
    el = el.on_action(cx.listener(|w, _: &org::ClockCancel, _, cx| w.org_clock_cancel(cx)));
    el = el.on_action(cx.listener(|w, _: &RevealInFileManager, _, cx| w.reveal_active(cx)));
    el = el.on_action(cx.listener(|w, _: &IconAndColour, window, cx| w.icon_and_colour_active(window, cx)));
    el = el.on_action(cx.listener(|w, _: &HeadingIconAndColour, window, cx| w.heading_icon_and_colour_at_point(window, cx)));
    el = el.on_action(cx.listener(|w, _: &SaveAnyway, _, cx| w.save_anyway(cx)));
    el = el.on_action(cx.listener(|w, _: &KeepMine, _, cx| w.keep_mine(cx)));
    el = el.on_action(cx.listener(|w, _: &TakeTheirs, window, cx| w.take_theirs(window, cx)));
    el = el.on_action(cx.listener(|w, _: &ShowBoth, window, cx| w.show_both(window, cx)));
    el = el.on_action(cx.listener(|w, _: &CloseFile, window, cx| w.close_file(window, cx)));
    el = el.on_action(cx.listener(|w, _: &MoveFile, window, cx| w.prompt_move_file(window, cx)));
    el = el.on_action(cx.listener(|w, _: &LinksToMoved, window, cx| w.list_links_to_moved(window, cx)));
    el = el.on_action(cx.listener(|w, _: &OpenTodoList, window, cx| w.open_agenda(crate::agenda_view::ViewId::Todo, window, cx)));
    el = el.on_action(cx.listener(|w, _: &OpenTagsView, window, cx| w.agenda_match_prompt(window, cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::Filter, window, cx| w.agenda_filter_prompt(window, cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::ClearFilter, _, cx| w.agenda_clear_filter(cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::Jump, window, cx| w.agenda_jump_selected(false, window, cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::JumpOther, window, cx| w.agenda_jump_selected(true, window, cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::Todo, _, cx| w.agenda_todo_selected(cx)));
    el = el.on_action(cx.listener(|w, _: &OpenAgenda, window, cx| w.agenda_command(window, cx)));
    el = el.on_action(cx.listener(|w, _: &OpenAgendaWeek, window, cx| w.agenda_open_week(window, cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::Forward, _, cx| w.agenda_step(1, cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::Back, _, cx| w.agenda_step(-1, cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::Today, _, cx| w.agenda_today(cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::Day, _, cx| w.agenda_span(org_index::Span::Day, cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::Week, _, cx| w.agenda_span(org_index::Span::Week, cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::Month, _, cx| w.agenda_span(org_index::Span::Month, cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::Refresh, _, cx| w.agenda_request(cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::Next, _, cx| w.agenda_select(1, cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::Previous, _, cx| w.agenda_select(-1, cx)));
    el = el.on_action(cx.listener(|w, _: &agenda::Close, window, cx| w.agenda_close(window, cx)));
    el = el.on_action(cx.listener(|w, _: &OpenCapture, window, cx| w.capture_start(None, window, cx)));
    el = el.on_action(cx.listener(|w, _: &OpenCaptureSelect, window, cx| w.capture_pick(window, cx)));
    el = el.on_action(cx.listener(|w, _: &capture::Finalize, window, cx| w.capture_finalize(window, cx)));
    el = el.on_action(cx.listener(|w, _: &capture::Refile, window, cx| w.capture_refile(window, cx)));
    el = el.on_action(cx.listener(|w, _: &capture::Abort, window, cx| w.capture_abort(window, cx)));
    // Plan 11: export, the reader and the template commands.
    el = el.on_action(cx.listener(|w, _: &ExportPreview, window, cx| crate::export_preview::open(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &ExportMarkdown, window, cx| crate::export_run::export(w, Format::Markdown, window, cx)));
    el = el.on_action(cx.listener(|w, _: &ExportHtml, window, cx| crate::export_run::export(w, Format::Html, window, cx)));
    el = el.on_action(cx.listener(|w, _: &ExportPdf, window, cx| crate::export_run::export(w, Format::Pdf, window, cx)));
    el = el.on_action(cx.listener(|w, _: &ExportDocx, window, cx| crate::export_run::export(w, Format::Docx, window, cx)));
    el = el.on_action(cx.listener(|w, _: &ExportEpub, window, cx| crate::export_run::export(w, Format::Epub, window, cx)));
    el = el.on_action(cx.listener(|w, _: &ExportPinTemplate, _, cx| crate::export_preview::pin_template(w, cx)));
    el = el.on_action(cx.listener(|w, _: &NewFromTemplate, window, cx| crate::new_from_template::new_from_template(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &SampleDocuments, window, cx| crate::new_from_template::sample_documents(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::TemplatePick, _, cx| crate::export_preview::template_pick(w, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::Export, window, cx| crate::export_preview::export(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::FormatNext, _, cx| crate::export_preview::format_next(w, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::Contents, _, cx| crate::export_preview::toggle_contents(w, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::JumpToSource, window, cx| crate::export_preview::jump_to_source(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::ZoomIn, _, cx| crate::export_preview::page_command(w, crate::export_preview::PageCommand::ZoomIn, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::ZoomOut, _, cx| crate::export_preview::page_command(w, crate::export_preview::PageCommand::ZoomOut, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::ZoomWidth, _, cx| crate::export_preview::page_command(w, crate::export_preview::PageCommand::FitWidth, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::ZoomPage, _, cx| crate::export_preview::page_command(w, crate::export_preview::PageCommand::FitPage, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::PageDown, _, cx| crate::export_preview::page_command(w, crate::export_preview::PageCommand::Next, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::PageUp, _, cx| crate::export_preview::page_command(w, crate::export_preview::PageCommand::Previous, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::FirstPage, _, cx| crate::export_preview::page_command(w, crate::export_preview::PageCommand::First, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::LastPage, _, cx| crate::export_preview::page_command(w, crate::export_preview::PageCommand::Last, cx)));
    el = el.on_action(cx.listener(|w, _: &preview::Close, window, cx| crate::export_preview::close(w, window, cx)));
    el = el.on_action(cx.listener(|w, _: &About, _, cx| {
        w.message(
            format!("Org Mode Zero {} \u{2014} themes from doom-themes (MIT), fonts iA Writer (OFL)", env!("CARGO_PKG_VERSION")),
            cx,
        );
    }));
    el
}
