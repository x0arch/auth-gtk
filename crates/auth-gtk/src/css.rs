// Colors, sizes and gradients from WebClients/applications/authenticator/src/app/main.scss.
pub const PROTON_CSS: &str = r#"
:root {
    --auth-text: white;
    --auth-selected: #7350ff;
    --auth-slider: #6e6c7d;
    --auth-weak: #dfdfdf;
    --auth-base: #161514;
    --auth-field: #3e3c3a;
    --auth-border: #7a7aad;
    --auth-subtle: #38384c;
    --auth-dialog: #2d2b29;
    --auth-hover: #6d697d;
    --auth-link: #a28aff;
    --auth-faint: #302d45;
    --auth-ring: #23184d;
    --auth-focus: #8f73ff;
    --auth-danger: #f08fa4;
    --auth-field-edge: rgba(0,0,0,0.5);
    --auth-raised: #4a4846;
    --auth-active: #54504d;
    --auth-card: rgba(255,255,255,0.04);
    --auth-icon: #24212b;
    --auth-shade: rgba(0,0,0,0.5);
    --auth-surface-active: rgba(255,255,255,0.08);
}
window.auth-light {
    --auth-text: #2b2442;
    --auth-selected: #5817d1;
    --auth-slider: #cac4dc;
    --auth-weak: #52527a;
    --auth-base: #fbf9fe;
    --auth-field: #e4e4e4;
    --auth-border: #9994d1;
    --auth-subtle: #e3dffa;
    --auth-dialog: #fbf9fe;
    --auth-hover: #a4a9b5;
    --auth-link: #5817d1;
    --auth-faint: #ece5ff;
    --auth-ring: #ece5ff;
    --auth-focus: #5817d1;
    --auth-danger: #cc2d4f;
    --auth-field-edge: white;
    --auth-raised: #ccc8db;
    --auth-active: #d2cde5;
    --auth-card: rgba(255,255,255,0.66);
    --auth-icon: #efefef;
    --auth-shade: rgba(0,0,0,0.15);
    --auth-surface-active: rgba(194,194,194,0.4);
}

window.main-app-window {
    background-color: var(--auth-base);
    background-image: url("resource:///io/github/x0arch/AuthGtk/noise.png"), linear-gradient(180deg, #3a3836 0%, var(--auth-base) 100%);
    background-repeat: repeat, no-repeat;
    background-size: 200px 200px, 100% 100%;
    color: var(--auth-text);
    font-family: "Inter Variable", Inter, sans-serif;
    font-size: 14px;
    line-height: 20px;
}
.main-app-window button, .main-app-window entry, .main-app-window dropdown {
    min-height: 0; min-width: 0; margin: 0; outline: none;
    text-shadow: none; -gtk-icon-shadow: none;
}
.main-app-window button { font-family: inherit; font-size: 14px; font-weight: 400; }
.proton-navbar { padding: 19px 24px 15px; }
.main-app-window .cta-add-button {
    background-color: #7350ff;
    background-image: linear-gradient(180deg, #7350ff 0%, #453099 100%);
    color: white; border-radius: 9999px; font-weight: 600; font-size: 14px;
    padding: 7px 15px; border: 1px solid rgba(255,255,255,0.12); min-height: 20px; letter-spacing: -0.15px;
    box-shadow: 0 1px 24px rgba(153,94,255,0.25), inset 0 1px 4px rgba(255,255,255,0.25);
}
.main-app-window .navbar-add-button { padding: 6px 15px 6px 16px; min-height: 20px; font-weight: 600; }
.navbar-add-button image, .navbar-add-button label { color: white; opacity: 1; filter: none; }
.main-app-window .cta-add-button:hover { background-image: none; background-color: #8162ff; }
.main-app-window .cta-add-button:focus { background-image: none; background-color: #8f73ff; }
.main-app-window .cta-add-button:active { background-image: none; background-color: #8f73ff; }
.main-app-window .cta-add-button:disabled { opacity: 0.5; }
/* GTK gives Add keyboard focus at startup and when a dialog closes. Keep that
   idle state independent of focus while preserving hover and press colors. */
.main-app-window .navbar-add-button:not(:active):not(:hover) {
    background-image: linear-gradient(180deg, #7350ff 0%, #453099 100%);
}
.main-app-window .navbar-add-button:focus-visible { outline: 1px solid #a28aff; outline-offset: 3px; }
.main-app-window entry.proton-search-input {
    background: var(--auth-field); color: var(--auth-text); border-radius: 9999px;
    border: 1px solid var(--auth-field-edge); padding: 5px 12px; box-shadow: none; min-height: 20px;
}
.main-app-window entry.proton-search-input:hover { border-color: var(--auth-hover); }
.main-app-window:not(:backdrop) entry.proton-search-input:focus-within { background: var(--auth-base); border-color: var(--auth-focus); box-shadow: 0 0 0 3px var(--auth-ring); }
.main-app-window entry.proton-search-input > text { min-height: 20px; padding: 0; margin: 0; background: transparent; box-shadow: none; }
.proton-search-input image { color: var(--auth-weak); opacity: 1; margin-right: 8px; }
.proton-search-input image:last-child {
    -gtk-icon-size: 12px; padding: 5px 6px; margin: -5px -2px -5px 2px; border-radius: 9999px;
}
.proton-search-input image:last-child:hover { background: var(--auth-surface-active); }
.proton-search-input text placeholder { color: var(--auth-weak); opacity: 1; font-weight: 400; }
.main-app-window .proton-gear-button, .main-app-window .modal-close-btn {
    background: transparent; color: var(--auth-weak); border: none; box-shadow: none;
    border-radius: 6px; padding: 6px; min-width: 20px; min-height: 20px;
}
.main-app-window .proton-gear-button { padding: 10px; margin: -4px 0; }
.main-app-window .proton-gear-button:hover, .main-app-window .modal-close-btn:hover { background: var(--auth-surface-active); }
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
    background-color: var(--auth-card);
    background-image: linear-gradient(180deg,rgba(255,255,255,0.08) 0%,rgba(255,255,255,0.04) 15.89%);
    color: var(--auth-text); border: none;
    box-shadow: inset 0 0 0 1px rgba(255,255,255,0.15), 0 2px 8px rgba(0,0,0,0.16); border-radius: 18px;
    padding: 16px 17px 14px; margin: 0; outline: none; filter: none; transition: filter 200ms ease;
}
.main-app-window .proton-item-card:hover, .main-app-window .proton-item-card:active { filter: brightness(1.05); }
.item-logo-box { background: var(--auth-icon); border-radius: 8px; min-width: 36px; min-height: 36px; }
.item-logo-text { font-size: 24px; font-weight: 500; line-height: 34px; color: #b578d9; }
.item-issuer-title { font-size: 14px; font-weight: 500; color: var(--auth-text); }
.item-account-subtitle { font-size: 12px; line-height: 17px; color: var(--auth-weak); }
.item-divider { background: rgba(120,120,120,0.1); min-width: 34px; min-height: 1px; margin: 10px -17px 8px; }
.item-current-code { font-family: "Liberation Mono", monospace; font-size: 28px; font-weight: 500; line-height: 40px; letter-spacing: 1px; color: var(--auth-text); }
.item-current-code label { font: inherit; color: inherit; padding: 0; margin: 0; }
.item-current-code .boxed-digit { border: 1px solid rgba(255,255,255,0.15); border-radius: 4px; padding: 0 4px; }
.item-next-title { font-size: 12px; line-height: 17px; color: var(--auth-weak); }
.item-next-code { font-family: "Liberation Mono", monospace; font-size: 14px; color: var(--auth-text); }
scrim, .main-app-window dialog dimming { background: var(--auth-shade); }
.main-app-window dialog.nested-dialog dimming { background: transparent; }
.covered-dialog .modal-card { filter: brightness(0.5); }
.main-app-window dialog { background: transparent; box-shadow: none; border: none; }
.main-app-window dialog sheet { background: var(--auth-dialog); border: none; border-radius: 12px; box-shadow: none; }
.modal-window { font-family: "Inter Variable", Inter, sans-serif; font-size: 14px; color: var(--auth-text); }
.modal-card {
    background: var(--auth-dialog); color: var(--auth-text); border-radius: 12px;
    border: none; box-shadow: 0 8px 24px rgba(0,0,0,0.4);
}
.modal-card headerbar { background: transparent; padding: 24px 32px 12px; border: none; box-shadow: none; min-height: 28px; }
.modal-card headerbar > windowhandle > box { padding: 0; margin: 0; }
.modal-card headerbar > windowhandle { filter: none; }
.modal-header-title { font-size: 20px; font-weight: 700; line-height: 29px; color: var(--auth-text); opacity: 1; }
.modal-header .modal-header-title { min-height: 29px; }
.modal-header { min-height: 24px; }
.delete-dialog .modal-header-title { font-size: 16px; font-weight: 700; line-height: 23px; min-height: 23px; }
.main-app-window .delete-dialog .proton-outline-btn, .main-app-window .compact-dialog .proton-outline-btn { border-radius: 9999px; padding: 7px 15px; }
.main-app-window .delete-dialog .proton-outline-btn:hover { background: #545250; }
.sync-description { font-size: 14px; color: var(--auth-weak); }
.empty-placeholder { opacity: 1; }
.auth-light .empty-placeholder { opacity: 0.22; }
.empty-search-title { font-size: 16px; font-weight: 500; }
.empty-state-title { font-size: 18px; font-weight: 700; color: var(--auth-text); }
.main-app-window .empty-state-action { border-radius: 9999px; padding: 7px 16px; }
.main-app-window .empty-state-action.proton-outline-btn { border-radius: 9999px; padding: 7px 16px; }
.main-app-window .sync-toggle switch:disabled { opacity: 1; }
.main-app-window switch.sync-loading:checked slider { background-image: none; background-color: #6e6c7d; }
.sync-toggle spinner { color: var(--auth-weak); }
.main-app-window .sync-dialog .sync-action { border-radius: 9999px; padding: 7px 15px; }
.main-app-window .modal-header .modal-close-btn { padding: 9px; min-height: 16px; min-width: 16px; border: 1px solid transparent; border-radius: 8px; margin-right: -10px; color: var(--auth-text); }
.main-app-window .header-icon-only .modal-header .modal-close-btn { margin-top: -10px; }
.form-error { color: var(--auth-danger); font-size: 13px; line-height: 19px; }
.main-app-window .proton-danger-btn { background: #f08fa4; color: #241c20; border: none; border-radius: 9999px; padding: 8px 16px; min-height: 20px; box-shadow: none; }
.main-app-window .proton-danger-btn:hover { background: #ffa4b7; }
.main-app-window .import-menu > contents { border-color: var(--auth-border); border-radius: 6px; padding: 4px 0; box-shadow: none; }
.main-app-window .import-menu button { background: transparent; border: none; border-radius: 0; box-shadow: none; font-weight: 400; padding: 8px 16px; min-height: 20px; }
.main-app-window .import-menu button:hover { background: #7350ff; color: white; }
.main-app-window .proton-help-link { color: var(--auth-link); background: transparent; border: none; box-shadow: none; padding: 0; }
.main-app-window .settings-actions > menubutton > button,
.main-app-window .settings-actions > button.proton-outline-btn {
    background: var(--auth-field); color: var(--auth-text); border: 1px solid var(--auth-surface-active);
    box-shadow: none; border-radius: 8px; padding: 6px 12px;
    min-height: 22px; font-weight: 400;
}
.main-app-window .settings-actions > menubutton > button > box { padding: 0; margin: 0; min-height: 0; }
.main-app-window .settings-actions > menubutton > button:hover,
.main-app-window .settings-actions > button.proton-outline-btn:hover { background: var(--auth-field); border-color: rgba(255,255,255,0.04); }
.password-warning { color: var(--auth-text); font-size: 14px; }
.main-app-window .app-lock-dialog .proton-outline-btn { border-radius: 9999px; padding: 7px 15px; }
.main-app-window .compact-password-entry { background: var(--auth-field); color: var(--auth-text); border: 1px solid var(--auth-field-edge); border-radius: 8px; padding: 7px 12px; min-height: 20px; box-shadow: none; }
.main-app-window .compact-password-entry:hover { border-color: var(--auth-hover); }
.main-app-window:not(:backdrop) .compact-password-entry:focus-within,
.main-app-window:not(:backdrop) .compact-password-entry:focus-within:hover { background: var(--auth-base); border-color: var(--auth-focus); box-shadow: 0 0 0 3px var(--auth-ring); }
.main-app-window .compact-password-entry > text { background: transparent; border: none; padding: 0; min-height: 20px; color: var(--auth-text); }
.main-app-window .compact-password-entry > text placeholder { color: var(--auth-weak); opacity: 1; }
.main-app-window .password-peek-icon { opacity: 1; color: var(--auth-text); border-radius: 8px; border: 1px solid transparent; padding: 5px; margin: -4px -3px -4px 3px; }
.main-app-window .password-peek-icon:hover { background: rgba(255,255,255,0.04); color: var(--auth-text); }
.main-app-window .password-peek-icon:active { background: var(--auth-surface-active); }
.unlock-view-root { outline: none; }
.unlock-icon { opacity: 0.61; }
.unlock-title { font-size: 28px; font-weight: 700; line-height: 40px; color: var(--auth-text); }
.unlock-subtitle { font-size: 16px; font-weight: 400; line-height: 23px; color: var(--auth-text); }
.unlock-error-title { font-size: 16px; font-weight: 700; line-height: 23px; color: var(--auth-danger); }
.unlock-error-subtitle { font-size: 12px; font-weight: 400; line-height: 17px; color: var(--auth-danger); }
.main-app-window .unlock-password-entry,
.main-app-window:backdrop .unlock-password-entry:focus-within { background: var(--auth-field); color: var(--auth-text); border: 1px solid var(--auth-field-edge); border-radius: 8px; padding: 11px 12px; min-height: 20px; box-shadow: none; }
.main-app-window .unlock-password-entry:hover,
.main-app-window:backdrop .unlock-password-entry:focus-within:hover { border-color: var(--auth-hover); }
.main-app-window:not(:backdrop) .unlock-password-entry:focus-within,
.main-app-window:not(:backdrop) .unlock-password-entry:focus-within:hover { background: var(--auth-base); border-color: var(--auth-focus); box-shadow: 0 0 0 3px var(--auth-ring); }
.main-app-window .unlock-password-entry > text { background: transparent; border: none; padding: 0; min-height: 20px; color: var(--auth-text); }
.main-app-window .compact-password-entry:disabled, .main-app-window .unlock-password-entry:disabled { background: var(--auth-base); border-color: #4c4c65; color: #50505b; }
.main-app-window .unlock-submit-btn { padding: 9px 19px; min-height: 24px; font-size: 16px; font-weight: 600; line-height: 24px; }
.unlock-danger-toast { background: #f08fa4; color: #191927; border-radius: 12px; padding: 10px 10px 10px 14px; box-shadow: 0 4px 16px rgba(0,0,0,0.32); }
.unlock-danger-toast image { color: #191927; }
.unlock-danger-toast label { color: #191927; font-size: 13px; font-weight: 500; }
.main-app-window .unlock-danger-toast-close { background: transparent; color: #191927; border: none; box-shadow: none; border-radius: 6px; padding: 4px 6px; min-width: 24px; min-height: 24px; font-size: 16px; font-weight: 500; }
.main-app-window .unlock-danger-toast-close:hover { background: rgba(0,0,0,0.10); }
.modal-field-label { font-size: 12px; color: var(--auth-weak); min-height: 17px; line-height: 17px; }
.proton-field { background: var(--auth-field-edge); border: 1px solid var(--auth-subtle); border-radius: 12px; padding: 12px 16px; }
.proton-field.empty-field .modal-field-label { color: var(--auth-text); }
.proton-field entry text placeholder { color: var(--auth-weak); opacity: 1; font-size: 14px; }
.main-app-window .proton-field entry { background: transparent; border: none; box-shadow: none; color: var(--auth-text); padding: 0; min-height: 22px; }
.main-app-window .proton-field passwordentry, .main-app-window .proton-field passwordentry > text { background: transparent; border: none; box-shadow: none; color: var(--auth-text); padding: 0; min-height: 20px; }
.main-app-window:not(:backdrop) .proton-field:focus-within { border-color: #7350ff; }
.proton-field.error .modal-field-label { color: var(--auth-danger); }
.proton-field.error, .proton-field.error:focus-within { border-color: var(--auth-danger); }
.main-app-window .modal-field-entry { color: var(--auth-text); background: #232221; border: 1px solid var(--auth-subtle); border-radius: 8px; padding: 8px 12px; }
.main-app-window .advanced-toggle-btn { background: transparent; border: none; box-shadow: none; color: var(--auth-text); padding: 8px 16px; min-height: 20px; font-size: 14px; font-weight: 400; }
.advanced-toggle-btn label { font: inherit; }
.main-app-window .advanced-toggle-btn:hover { color: var(--auth-text); }
.main-app-window switch { background: var(--auth-base); background-image: none; border: 1px solid var(--auth-border); border-radius: 9999px; min-width: 38px; min-height: 22px; padding: 0; box-shadow: none; }
.main-app-window switch slider { background: var(--auth-slider); background-image: none; border: none; border-radius: 9999px; min-width: 18px; min-height: 22px; margin: -1px -2.5px; box-shadow: none; }
.main-app-window switch:checked { background: var(--auth-faint); }
.main-app-window switch:checked slider { background-color: var(--auth-selected); background-image: url("resource:///io/github/x0arch/AuthGtk/check.svg"); background-size: 14px 14px; background-position: center; background-repeat: no-repeat; }
.main-app-window switch:hover slider { background-color: #7350ff; }
.main-app-window switch:checked:hover slider { background-color: #8162ff; }
.main-app-window switch image { opacity: 0; }
.main-app-window .proton-outline-btn { background: var(--auth-field); color: var(--auth-text); border: 1px solid var(--auth-surface-active); box-shadow: none; border-radius: 8px; padding: 7px 15px; min-height: 20px; }
.main-app-window .proton-outline-btn:hover { background: var(--auth-field); border-color: rgba(255,255,255,0.04); }
.main-app-window .settings-dialog .modal-card headerbar { padding-left: 32px; padding-right: 32px; }
.proton-inline-row { min-height: 24px; }
.inline-field-label { font-size: 14px; color: var(--auth-text); }
.main-app-window .compact-select > button { background: var(--auth-field); color: var(--auth-text); border: 1px solid transparent; border-radius: 8px; padding: 6px 12px; min-height: 22px; box-shadow: none; font-size: 14px; font-weight: 400; }
.main-app-window .compact-select > button > box { padding: 0; margin: 0; min-height: 0; }
.main-app-window .compact-select > button:checked { border-color: var(--auth-selected); }
.main-app-window .compact-select > button label, .main-app-window .compact-select > button:checked label { color: var(--auth-text); }
.main-app-window .compact-select > button arrow {
    -gtk-icon-source: url("resource:///io/github/x0arch/AuthGtk/chevron-down.svg");
    min-width: 16px; min-height: 16px; margin-right: -5px;
}
.main-app-window .compact-select > button:checked arrow { color: var(--auth-weak); -gtk-icon-transform: rotate(180deg); }
.main-app-window .compact-select popover, .main-app-window .compact-select popover.background { background: transparent; box-shadow: none; }
.main-app-window .compact-select popover > contents { background: var(--auth-field); border: 1px solid var(--auth-border); border-radius: 6px; box-shadow: none; padding: 0; }
.main-app-window .compact-select popover listview { background: transparent; padding: 0; }
.main-app-window .compact-select popover row { background: transparent; color: var(--auth-weak); border: none; border-radius: 0; min-height: 22px; padding: 8px 12px; }
.main-app-window .compact-select popover row:selected { background: var(--auth-selected); color: white; }
.main-app-window .compact-select popover row:hover { background: #8162ff; color: white; }
.main-app-window .compact-select popover row image { opacity: 0; min-width: 0; }
.choice-group { background: var(--auth-field); border: 1px solid var(--auth-surface-active); border-radius: 6px; padding: 2px; }
.main-app-window .choice-group button { background: transparent; color: var(--auth-text); border: none; border-radius: 3px; box-shadow: none; padding: 4px 11px; min-height: 22px; font-weight: 400; }
.choice-group button:checked { background: var(--auth-selected); color: white; }
.main-app-window .choice-group button label { color: inherit; }
.settings-section-title { font-size: 14px; font-weight: 700; color: var(--auth-text); }
.settings-subtitle { font-size: 12px; line-height: 17px; color: var(--auth-weak); }
.main-app-window popover > contents { background: var(--auth-field); color: var(--auth-text); border: 1px solid var(--auth-raised); border-radius: 8px; padding: 0; box-shadow: 0 4px 12px rgba(0,0,0,0.4); }
.main-app-window popover.proton-context-menu, .main-app-window popover.proton-context-menu.background { background: transparent; padding: 0; border: none; box-shadow: none; }
.main-app-window popover.proton-context-menu > contents { background: #454545; border: 1px solid #626262; border-radius: 18px; padding: 5px; box-shadow: none; }
.main-app-window .proton-context-menu button { background: transparent; color: #e0e0e0; font-size: 14px; font-weight: 400; border: none; border-radius: 11px; box-shadow: none; padding: 6px 12px 6px 34px; min-width: 65px; min-height: 20px; }
.proton-context-menu button label { font: inherit; color: inherit; }
.main-app-window .proton-context-menu button:hover, .main-app-window .proton-context-menu button:focus-visible { background: #5b5b5b; }
.auth-light popover.proton-context-menu > contents { background: white; border-color: #cdc7c2; }
.auth-light .proton-context-menu button { color: #2e3436; }
.main-app-window.auth-light .proton-context-menu button:hover, .main-app-window.auth-light .proton-context-menu button:focus-visible { background: #e8e8e8; }
.main-app-window toast { background: white; color: #3e3c3a; border-radius: 12px; border: none; box-shadow: 0 4px 12px rgba(0,0,0,0.16); }
.main-app-window toast label { color: #3e3c3a; font-weight: 400; }
.main-app-window toast button { color: #3e3c3a; background: transparent; border: none; box-shadow: none; border-radius: 6px; }
.main-app-window toast button:hover { background: rgba(0,0,0,0.08); }

window.main-app-window.auth-light {
    background-image: url("resource:///io/github/x0arch/AuthGtk/noise.png");
    background-size: 200px 200px;
    background-blend-mode: difference;
}
.auth-light .proton-gear-button image, .auth-light .modal-close-btn image,
.auth-light .password-peek-icon, .auth-light .compact-select arrow,
.auth-light .proton-search-input image, .auth-light .advanced-toggle-btn image { filter: invert(1); }
.auth-light .compact-select > button { border-color: var(--auth-subtle); }
.auth-light .compact-select popover row { color: var(--auth-text); }
.auth-light toast { background: black; }
.auth-light toast label, .auth-light toast button { color: white; }
.auth-light .modal-field-entry { background: white; }
.auth-light .delete-dialog .proton-outline-btn:hover { background: var(--auth-active); }
.auth-light .proton-danger-btn { background: var(--auth-danger); color: white; }
.auth-light .item-current-code .boxed-digit { border-color: var(--auth-subtle); }
.auth-light .proton-danger-btn:hover { background: #b42443; }
"#;

// A non-dumpable process may not have access to the desktop settings portal.
thread_local! {
    static DESKTOP_THEME: Option<gtk4::gio::Settings> = {
        use gtk4::gio;
        gio::SettingsSchemaSource::default()
            .and_then(|source| source.lookup("org.gnome.desktop.interface", true))
            .filter(|schema| schema.has_key("color-scheme"))
            .map(|_| gio::Settings::new("org.gnome.desktop.interface"))
    };
}

pub fn apply_theme(theme: &str) {
    use gtk4::prelude::*;
    use libadwaita::{ColorScheme, StyleManager};

    StyleManager::default().set_color_scheme(match theme {
        "dark" => ColorScheme::ForceDark,
        "light" => ColorScheme::ForceLight,
        _ if !StyleManager::default().system_supports_color_schemes() => {
            let scheme = DESKTOP_THEME.with(|settings| settings.as_ref().map(|s| s.string("color-scheme")));
            match scheme.as_deref() {
                Some("prefer-dark") => ColorScheme::PreferDark,
                Some("prefer-light") => ColorScheme::PreferLight,
                _ => ColorScheme::Default,
            }
        }
        _ => ColorScheme::Default,
    });
}

pub fn track_theme(app: &libadwaita::Application) {
    use gtk4::prelude::*;
    use libadwaita::StyleManager;

    DESKTOP_THEME.with(|settings| {
        if let Some(settings) = settings {
            settings.connect_changed(Some("color-scheme"), |_, _| {
                use libadwaita::ColorScheme;
                if !matches!(StyleManager::default().color_scheme(), ColorScheme::ForceLight | ColorScheme::ForceDark) {
                    apply_theme("auto");
                }
            });
        }
    });
    app.connect_window_added(|_, window| {
        if !StyleManager::default().is_dark() {
            window.add_css_class("auth-light");
        }
    });
    let app = app.downgrade();
    StyleManager::default().connect_dark_notify(move |style| {
        if let Some(app) = app.upgrade() {
            for window in app.windows() {
                if style.is_dark() {
                    window.remove_css_class("auth-light");
                } else {
                    window.add_css_class("auth-light");
                }
            }
        }
    });
}
