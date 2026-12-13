// Colors, sizes and gradients from WebClients/applications/authenticator/src/app/main.scss.
pub const PROTON_CSS: &str = r#"
window.main-app-window {
    background-color: #161514;
    background-image: url("resource:///io/github/x0arch/AuthGtk/noise.png"), linear-gradient(180deg, #3a3836 0%, #161514 100%);
    background-repeat: repeat, no-repeat;
    background-size: 200px 200px, 100% 100%;
    color: #ffffff;
    font-family: "Inter Variable", Inter, sans-serif;
    font-size: 14px;
    line-height: 20px;
}
.main-app-window button, .main-app-window entry, .main-app-window dropdown {
    min-height: 0; min-width: 0; margin: 0; outline: none;
    text-shadow: none; -gtk-icon-shadow: none;
}
.main-app-window button { font-family: inherit; font-size: 14px; font-weight: 400; }
.proton-navbar { padding: 16px 24px; }
.main-app-window .cta-add-button {
    background-color: #7350ff;
    background-image: linear-gradient(180deg, #7350ff 0%, #453099 100%);
    color: white; border-radius: 9999px; font-weight: 600; font-size: 14px;
    padding: 7px 15px; border: 1px solid rgba(255,255,255,0.12); min-height: 20px; letter-spacing: -0.15px;
    box-shadow: 0 1px 24px rgba(153,94,255,0.25), inset 0 1px 4px rgba(255,255,255,0.25);
}
.main-app-window .navbar-add-button { padding: 6px 16px; min-height: 20px; font-weight: 600; }
.navbar-add-button image, .navbar-add-button label { color: white; opacity: 1; filter: none; }
.main-app-window .cta-add-button:hover { background-image: none; background-color: #8162ff; }
.main-app-window .cta-add-button:focus { background-image: none; background-color: #8f73ff; }
.main-app-window .cta-add-button:active { background-image: none; background-color: #8f73ff; }
.main-app-window .cta-add-button:disabled { opacity: 0.5; }
/* GTK gives Add keyboard focus at startup and when a dialog closes. Keep that
   idle state independent of focus; only a held press uses the solid color. */
.main-app-window .navbar-add-button:not(:active) {
    background-image: linear-gradient(180deg, #7350ff 0%, #453099 100%);
}
.main-app-window .navbar-add-button:focus-visible { outline: 1px solid #a28aff; outline-offset: 3px; }
.main-app-window entry.proton-search-input {
    background: #3e3c3a; color: white; border-radius: 9999px;
    border: 1px solid rgba(0,0,0,0.5); padding: 7px 12px; box-shadow: none; min-height: 20px;
}
.main-app-window entry.proton-search-input:hover { border-color: #6d697d; }
.main-app-window:not(:backdrop) entry.proton-search-input:focus-within { background: #161514; border-color: #8f73ff; box-shadow: 0 0 0 3px #23184d; }
.main-app-window entry.proton-search-input > text { min-height: 20px; padding: 0; margin: 0; background: transparent; box-shadow: none; }
.proton-search-input image { color: #dfdfdf; opacity: 1; margin-right: 8px; }
.proton-search-input text placeholder { color: #dfdfdf; opacity: 1; font-weight: 400; }
.proton-search-input.empty-search { caret-color: transparent; }
.main-app-window .proton-gear-button, .main-app-window .modal-close-btn {
    background: transparent; color: #dfdfdf; border: none; box-shadow: none;
    border-radius: 6px; padding: 6px; min-width: 20px; min-height: 20px;
}
.main-app-window .proton-gear-button:hover, .main-app-window .modal-close-btn:hover { background: rgba(255,255,255,0.08); }
.main-app-window toolbarview, .main-app-window toolbarview > .top-bar,
.proton-scroll-area, .proton-scroll-area viewport { background: transparent; box-shadow: none; border: none; }
/* Libadwaita dims custom toolbar contents through their windowhandle on backdrop. */
.main-app-window toolbarview > .top-bar > windowhandle,
.main-app-window toolbarview > .top-bar:backdrop > windowhandle { filter: none; transition: none; }
.proton-grid { background: transparent; padding: 0 24px 12px; }
.main-app-window .proton-grid flowboxchild,
.main-app-window .proton-grid flowboxchild:hover,
.main-app-window .proton-grid flowboxchild:selected,
.main-app-window .proton-grid flowboxchild:active {
    background: transparent; border: none; box-shadow: none;
    padding: 0; margin: 0; outline: none; filter: none; transition: none;
}
.main-app-window .proton-item-card {
    background-color: rgba(255,255,255,0.04);
    background-image: linear-gradient(180deg,rgba(255,255,255,0.08) 0%,rgba(255,255,255,0.04) 15.89%);
    color: white; border: 1px solid rgba(255,255,255,0.12);
    box-shadow: 0 2px 8px rgba(0,0,0,0.16); border-radius: 18px;
    padding: 16px; margin: 0; outline: none; filter: none; transition: none;
}
.item-logo-box { background: transparent; border-radius: 8px; min-width: 36px; min-height: 36px; }
.item-logo-fallback { background: #24212b; }
.item-logo-text { font-size: 24px; font-weight: 500; line-height: 34px; color: #b578d9; }
.item-issuer-title { font-size: 14px; font-weight: 500; color: white; }
.item-account-subtitle { font-size: 12px; line-height: 17px; color: #dfdfdf; }
.item-divider { background: rgba(120,120,120,0.1); min-height: 1px; margin: 10px 0; }
.item-current-code { font-family: "Liberation Mono", monospace; font-size: 28px; font-weight: 400; line-height: 40px; letter-spacing: 1px; color: white; }
.item-current-code label { font: inherit; color: inherit; padding: 0; margin: 0; }
.item-current-code .boxed-digit { border: 1px solid rgba(255,255,255,0.15); border-radius: 4px; padding: 0 4px; }
.item-next-title { font-size: 12px; line-height: 17px; color: #dfdfdf; }
.item-next-code { font-family: "Liberation Mono", monospace; font-size: 14px; color: white; }
.main-app-window .item-next-copy-button { background: transparent; border: 1px solid transparent; box-shadow: none; padding: 4px 8px; margin: -4px -8px -4px 4px; border-radius: 8px; transition: background-color 120ms ease, border-color 120ms ease; }
.main-app-window .item-next-copy-button:active { background: rgba(115,80,255,0.22); border-color: rgba(143,115,255,0.45); }
.main-app-window .item-next-copy-button:focus-visible { outline: 1px solid #7350ff; outline-offset: 2px; }
scrim, .main-app-window dialog dimming { background: rgba(0,0,0,0.5); }
.main-app-window dialog.nested-dialog dimming { background: transparent; }
.covered-dialog .modal-card { filter: brightness(0.5); }
.main-app-window dialog, .main-app-window sheet { background: transparent; box-shadow: none; border: none; }
.modal-window { font-family: "Inter Variable", Inter, sans-serif; font-size: 14px; color: white; }
.modal-card {
    background: #2d2b29; color: white; border-radius: 12px;
    border: none; box-shadow: 0 8px 24px rgba(0,0,0,0.4);
}
.delete-dialog .modal-card { background: rgba(62,60,58,0.94); }
.modal-card headerbar { background: transparent; padding: 24px 32px 12px; border: none; box-shadow: none; min-height: 28px; }
.modal-card headerbar > windowhandle > box { padding: 0; margin: 0; }
.modal-card headerbar > windowhandle { filter: none; }
.modal-header-title { font-size: 20px; font-weight: 700; line-height: 29px; color: white; opacity: 1; }
.modal-header .modal-header-title { min-height: 29px; }
.modal-header { min-height: 24px; }
.delete-dialog .modal-header-title { font-size: 14px; font-weight: 600; line-height: 20px; min-height: 20px; }
.main-app-window .delete-dialog .proton-outline-btn, .main-app-window .compact-dialog .proton-outline-btn { border-radius: 9999px; padding: 7px 15px; }
.main-app-window .delete-dialog .proton-outline-btn { background: #4a4846; border-color: rgba(255,255,255,0.08); }
.main-app-window .delete-dialog .proton-outline-btn:hover { background: #545250; }
.sync-description { font-size: 14px; color: #dfdfdf; }
.empty-state-title { font-size: 16px; font-weight: 700; color: white; }
.main-app-window .empty-state-action { border-radius: 9999px; padding: 8px 16px; }
.main-app-window .empty-state-action.proton-outline-btn { border-radius: 9999px; padding: 8px 16px; }
.main-app-window .sync-toggle switch:disabled { opacity: 1; }
.main-app-window switch.sync-loading:checked slider { background-image: none; background-color: #6e6c7d; }
.sync-toggle spinner { color: #dfdfdf; }
.main-app-window .sync-dialog .sync-action { border-radius: 9999px; padding: 7px 15px; }
.main-app-window .modal-header .modal-close-btn { padding: 9px; min-height: 16px; min-width: 16px; border: 1px solid transparent; border-radius: 8px; margin-right: -10px; color: white; }
.main-app-window .header-icon-only .modal-header .modal-close-btn { margin-top: -10px; }
.form-error { color: #f08fa4; font-size: 13px; line-height: 19px; }
.main-app-window .proton-danger-btn { background: #f08fa4; color: #241c20; border: none; border-radius: 9999px; padding: 8px 16px; min-height: 20px; box-shadow: none; }
.main-app-window .proton-danger-btn:hover { background: #ffa4b7; }
.main-app-window .import-menu > contents { border-color: #7a7aad; border-radius: 6px; padding: 4px 0; box-shadow: none; }
.main-app-window .import-menu button { background: transparent; border: none; border-radius: 0; box-shadow: none; font-weight: 400; padding: 8px 16px; min-height: 20px; }
.main-app-window .import-menu button:hover { background: #7350ff; }
.main-app-window .proton-help-link { color: #a28aff; background: transparent; border: none; box-shadow: none; padding: 0; }
.main-app-window .settings-actions > menubutton > button,
.main-app-window .settings-actions > button.proton-outline-btn {
    background: #3e3c3a; color: white; border: 1px solid rgba(255,255,255,0.08);
    box-shadow: none; border-radius: 8px; padding: 6px 12px;
    min-height: 22px; font-weight: 400;
}
.main-app-window .settings-actions > menubutton > button > box { padding: 0; margin: 0; min-height: 0; }
.main-app-window .settings-actions > menubutton > button:hover,
.main-app-window .settings-actions > button.proton-outline-btn:hover { background: #3e3c3a; border-color: rgba(255,255,255,0.04); }
.password-warning { color: white; font-size: 14px; }
.main-app-window .app-lock-dialog .proton-outline-btn { border-radius: 9999px; padding: 7px 15px; }
.main-app-window .compact-password-entry { background: #3e3c3a; color: white; border: 1px solid rgba(0,0,0,0.5); border-radius: 8px; padding: 7px 12px; min-height: 20px; box-shadow: none; }
.main-app-window .compact-password-entry:hover { border-color: #6d697d; }
.main-app-window:not(:backdrop) .compact-password-entry:focus-within,
.main-app-window:not(:backdrop) .compact-password-entry:focus-within:hover { background: #161514; border-color: #8f73ff; box-shadow: 0 0 0 3px #23184d; }
.main-app-window .compact-password-entry > text { background: transparent; border: none; padding: 0; min-height: 20px; color: white; }
.main-app-window .compact-password-entry > text placeholder { color: #dfdfdf; opacity: 1; }
.main-app-window .password-peek-icon { color: #dfdfdf; border-radius: 8px; border: 1px solid transparent; padding: 5px; margin: -4px -4px -4px 4px; }
.main-app-window .password-peek-icon:hover { background: rgba(255,255,255,0.04); color: #ffffff; }
.main-app-window .password-peek-icon:active { background: rgba(255,255,255,0.08); }
.unlock-view-root { outline: none; }
.unlock-title { font-size: 28px; font-weight: 700; line-height: 40px; color: #ffffff; }
.unlock-subtitle { font-size: 16px; font-weight: 400; line-height: 23px; color: #dfdfdf; }
.unlock-error-title { font-size: 16px; font-weight: 700; line-height: 23px; color: #f08fa4; }
.unlock-error-subtitle { font-size: 12px; font-weight: 400; line-height: 17px; color: #f08fa4; }
.main-app-window .unlock-password-entry,
.main-app-window:backdrop .unlock-password-entry:focus-within { background: #3e3c3a; color: white; border: 1px solid rgba(0,0,0,0.5); border-radius: 8px; padding: 11px 12px; min-height: 20px; box-shadow: none; }
.main-app-window .unlock-password-entry:hover,
.main-app-window:backdrop .unlock-password-entry:focus-within:hover { border-color: #6d697d; }
.main-app-window:not(:backdrop) .unlock-password-entry:focus-within,
.main-app-window:not(:backdrop) .unlock-password-entry:focus-within:hover { background: #161514; border-color: #8f73ff; box-shadow: 0 0 0 3px #23184d; }
.main-app-window .unlock-password-entry > text { background: transparent; border: none; padding: 0; min-height: 20px; color: white; }
.main-app-window .compact-password-entry:disabled, .main-app-window .unlock-password-entry:disabled { background: #161514; border-color: #4c4c65; color: #50505b; }
.main-app-window .unlock-submit-btn { padding: 9px 19px; min-height: 24px; font-size: 16px; font-weight: 600; line-height: 24px; }
.unlock-danger-toast { background: #f08fa4; color: #191927; border-radius: 12px; padding: 10px 10px 10px 14px; box-shadow: 0 4px 16px rgba(0,0,0,0.32); }
.unlock-danger-toast image { color: #191927; }
.unlock-danger-toast label { color: #191927; font-size: 13px; font-weight: 500; }
.main-app-window .unlock-danger-toast-close { background: transparent; color: #191927; border: none; box-shadow: none; border-radius: 6px; padding: 4px 6px; min-width: 24px; min-height: 24px; font-size: 16px; font-weight: 500; }
.main-app-window .unlock-danger-toast-close:hover { background: rgba(0,0,0,0.10); }
.modal-field-label { font-size: 12px; color: #dfdfdf; min-height: 17px; line-height: 17px; }
.proton-field { background: rgba(0,0,0,0.5); border: 1px solid #38384c; border-radius: 12px; padding: 12px 16px; }
.proton-field.empty-field .modal-field-label { color: white; }
.proton-field entry text placeholder { color: #dfdfdf; opacity: 1; font-size: 14px; }
.main-app-window .proton-field entry { background: transparent; border: none; box-shadow: none; color: white; padding: 0; min-height: 22px; }
.main-app-window .proton-field passwordentry, .main-app-window .proton-field passwordentry > text { background: transparent; border: none; box-shadow: none; color: white; padding: 0; min-height: 20px; }
.main-app-window:not(:backdrop) .proton-field:focus-within { border-color: #7350ff; }
.proton-field.error .modal-field-label { color: #f08fa4; }
.proton-field.error, .proton-field.error:focus-within { border-color: #f08fa4; }
.main-app-window .modal-field-entry { color: white; background: #232221; border: 1px solid #38384c; border-radius: 8px; padding: 8px 12px; }
.main-app-window .advanced-toggle-btn { background: transparent; border: none; box-shadow: none; color: #dfdfdf; padding: 8px 16px; min-height: 20px; font-size: 14px; font-weight: 400; }
.advanced-toggle-btn label { font: inherit; }
.main-app-window .advanced-toggle-btn:hover { color: white; }
.main-app-window switch { background: #2d2b29; background-image: none; border: 1px solid #7a7aad; border-radius: 9999px; min-width: 38px; min-height: 22px; padding: 0; box-shadow: none; }
.main-app-window switch slider { background: #625f70; background-image: none; border: none; border-radius: 9999px; min-width: 18px; min-height: 22px; margin: -1px -2.5px; box-shadow: none; }
.main-app-window switch:checked { background: #302d45; }
.main-app-window switch:checked slider { background-color: #7350ff; background-image: url("resource:///io/github/x0arch/AuthGtk/check.svg"); background-size: 14px 14px; background-position: center; background-repeat: no-repeat; }
.main-app-window switch:hover slider { background-color: #7350ff; }
.main-app-window switch:checked:hover slider { background-color: #8162ff; }
.main-app-window switch image { opacity: 0; }
.main-app-window .proton-outline-btn { background: #3e3c3a; color: white; border: 1px solid rgba(255,255,255,0.08); box-shadow: none; border-radius: 8px; padding: 7px 15px; min-height: 20px; }
.main-app-window .proton-outline-btn:hover { background: #3e3c3a; border-color: rgba(255,255,255,0.04); }
.main-app-window .settings-dialog .modal-card headerbar { padding-left: 32px; padding-right: 32px; }
.proton-inline-row { min-height: 24px; }
.inline-field-label { font-size: 14px; color: white; }
.main-app-window .compact-select > button { background: #3e3c3a; color: white; border: 1px solid transparent; border-radius: 8px; padding: 6px 12px; min-height: 22px; box-shadow: none; font-size: 14px; font-weight: 400; }
.main-app-window .compact-select > button > box { padding: 0; margin: 0; min-height: 0; }
.main-app-window .compact-select > button:checked { border-color: #7350ff; }
.main-app-window .compact-select > button label, .main-app-window .compact-select > button:checked label { color: white; }
.main-app-window .compact-select > button:checked arrow { color: #dfdfdf; -gtk-icon-transform: rotate(180deg); }
.main-app-window .compact-select popover, .main-app-window .compact-select popover.background { background: transparent; box-shadow: none; }
.main-app-window .compact-select popover > contents { background: #3e3c3a; border: 1px solid #7a7aad; border-radius: 6px; box-shadow: none; padding: 0; }
.main-app-window .compact-select popover listview { background: transparent; padding: 0; }
.main-app-window .compact-select popover row { background: transparent; color: #dfdfdf; border: none; border-radius: 0; min-height: 22px; padding: 8px 12px; }
.main-app-window .compact-select popover row:selected { background: #7350ff; color: white; }
.main-app-window .compact-select popover row:hover { background: #8162ff; color: white; }
.main-app-window .compact-select popover row image { opacity: 0; min-width: 0; }
.choice-group { background: #3e3c3a; border: 1px solid rgba(255,255,255,0.08); border-radius: 6px; padding: 2px; }
.main-app-window .choice-group button { background: transparent; color: #dfdfdf; border: none; border-radius: 3px; box-shadow: none; padding: 4px 11px; min-height: 22px; font-weight: 400; }
.choice-group button:checked { background: #7350ff; color: white; }
.main-app-window .choice-group button label { color: inherit; }
.settings-section-title { font-size: 14px; font-weight: 700; color: white; }
.settings-subtitle { font-size: 12px; line-height: 17px; color: #dfdfdf; }
.main-app-window popover > contents { background: #3e3c3a; color: white; border: 1px solid #4a4846; border-radius: 8px; padding: 0; box-shadow: 0 4px 12px rgba(0,0,0,0.4); }
.main-app-window popover.proton-context-menu, .main-app-window popover.proton-context-menu.background { background: transparent; padding: 0; border: none; box-shadow: none; }
.main-app-window popover.proton-context-menu > contents { background: #3e3c3a; border: 1px solid #4a4846; border-radius: 18px; padding: 0; box-shadow: none; }
.main-app-window .proton-context-menu button { background: transparent; color: #dfdfdf; font-size: 14px; font-weight: 400; border: none; border-radius: 12px; box-shadow: none; padding: 8px 12px 8px 36px; min-width: 64px; min-height: 20px; }
.proton-context-menu button label { font: inherit; color: inherit; }
.proton-context-menu button:hover { background: #54504d; }
.main-app-window toast { background: #dfdfdf; color: #3e3c3a; border-radius: 12px; border: none; box-shadow: 0 4px 12px rgba(0,0,0,0.16); }
.main-app-window toast label { color: #3e3c3a; font-weight: 400; }
.main-app-window toast button { color: #3e3c3a; background: transparent; border: none; box-shadow: none; border-radius: 6px; }
.main-app-window toast button:hover { background: rgba(0,0,0,0.08); }

"#;

pub fn force_dark_theme() {
    libadwaita::StyleManager::default().set_color_scheme(libadwaita::ColorScheme::ForceDark);
}
