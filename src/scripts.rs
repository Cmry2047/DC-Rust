/// Escapes a Rust string into a valid JS string literal (`"..."`).
pub fn js_string_literal(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Builds the preload initialization script injected before Discord loads.
pub fn build_init_script(block_telemetry: bool, initial_css: &str) -> String {
    let css_lit = js_string_literal(initial_css);
    let block_flag = if block_telemetry { "true" } else { "false" };

    format!(
        r#"(function() {{
  if (window.__DC_RUST_INIT__) return;
  window.__DC_RUST_INIT__ = true;
  window.__DC_RUST_BLOCK_TELEMETRY__ = {block_flag};
  window.__DC_RUST_PENDING_CSS__ = {css_lit};

  // 1. Lightweight telemetry & analytics blocker (returns clean 204 so Discord UI never errors)
  const TELEMETRY_RE = /(\/api\/(v\d+\/)?(science|metrics|track)\b|sentry\.io|google-analytics\.com|googletagmanager\.com|doubleclick\.net|datadoghq\.com|segment\.(io|com)|mixpanel\.com)/i;

  function isBlocked(url) {{
    if (!window.__DC_RUST_BLOCK_TELEMETRY__) return false;
    try {{
      const s = typeof url === 'string' ? url : (url && url.url) ? url.url : String(url || '');
      return TELEMETRY_RE.test(s);
    }} catch (_) {{
      return false;
    }}
  }}

  if (typeof window.fetch === 'function') {{
    const origFetch = window.fetch.bind(window);
    window.fetch = function(input, init) {{
      if (isBlocked(input)) {{
        return Promise.resolve(new Response(null, {{ status: 204, statusText: 'No Content' }}));
      }}
      return origFetch(input, init);
    }};
  }}

  if (typeof XMLHttpRequest !== 'undefined') {{
    const origOpen = XMLHttpRequest.prototype.open;
    const origSend = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.open = function(method, url) {{
      this.__dcRustBlocked = isBlocked(url);
      return origOpen.apply(this, arguments);
    }};
    XMLHttpRequest.prototype.send = function() {{
      if (this.__dcRustBlocked) {{
        Object.defineProperty(this, 'readyState', {{ value: 4, configurable: true }});
        Object.defineProperty(this, 'status', {{ value: 204, configurable: true }});
        if (typeof this.onreadystatechange === 'function') {{
          try {{ this.onreadystatechange(); }} catch (_) {{}}
        }}
        if (typeof this.onload === 'function') {{
          try {{ this.onload(); }} catch (_) {{}}
        }}
        return;
      }}
      return origSend.apply(this, arguments);
    }};
  }}

  if (navigator && typeof navigator.sendBeacon === 'function') {{
    const origBeacon = navigator.sendBeacon.bind(navigator);
    navigator.sendBeacon = function(url, data) {{
      if (isBlocked(url)) return true;
      return origBeacon(url, data);
    }};
  }}

  // 2. Live Custom CSS injector
  window.__DC_RUST_APPLY_CSS__ = function(cssText) {{
    window.__DC_RUST_PENDING_CSS__ = cssText || '';
    const root = document.head || document.documentElement;
    if (!root) return;
    let el = document.getElementById('dc-rust-custom-css');
    if (!el) {{
      el = document.createElement('style');
      el.id = 'dc-rust-custom-css';
      root.appendChild(el);
    }}
    el.textContent = window.__DC_RUST_PENDING_CSS__;
  }};

  function ensureStartupStyle() {{
    if (document.documentElement) {{
      document.documentElement.style.backgroundColor = '#1e1f22';
    }}
    window.__DC_RUST_APPLY_CSS__(window.__DC_RUST_PENDING_CSS__);
  }}

  if (document.readyState === 'loading') {{
    document.addEventListener('DOMContentLoaded', ensureStartupStyle, {{ once: true }});
  }} else {{
    ensureStartupStyle();
  }}

  // 3. Global Mute / Deafen helpers (works across EN/ID locales + keyboard fallback)
  function clickAudioControl(kind) {{
    const selectors = kind === 'mute'
      ? [
          'button[aria-label="Mute"]',
          'button[aria-label="Unmute"]',
          'button[aria-label="Bisukan"]',
          'button[aria-label="Bunyikan"]',
          'button[aria-label*="Mute" i][role="switch"]',
          'button[aria-label*="Bisukan" i][role="switch"]'
        ]
      : [
          'button[aria-label="Deafen"]',
          'button[aria-label="Undeafen"]',
          'button[aria-label="Tulikan"]',
          'button[aria-label="Batal Tulikan"]',
          'button[aria-label*="Deafen" i][role="switch"]',
          'button[aria-label*="Tulikan" i][role="switch"]'
        ];

    for (const sel of selectors) {{
      const btn = document.querySelector(sel);
      if (btn) {{
        btn.click();
        return true;
      }}
    }}

    // Fallback: locate buttons inside Discord's bottom-left voice/user panel
    const panels = document.querySelectorAll('section[aria-label*="User" i] button[role="switch"], section[aria-label*="Pengguna" i] button[role="switch"]');
    const idx = kind === 'mute' ? 0 : 1;
    if (panels && panels.length > idx) {{
      panels[idx].click();
      return true;
    }}

    // Last fallback: Discord native web shortcut (Ctrl+Shift+M / Ctrl+Shift+D)
    const key = kind === 'mute' ? 'M' : 'D';
    const code = kind === 'mute' ? 'KeyM' : 'KeyD';
    const ev = new KeyboardEvent('keydown', {{
      key: key,
      code: code,
      ctrlKey: true,
      shiftKey: true,
      bubbles: true,
      cancelable: true
    }});
    document.dispatchEvent(ev);
    return false;
  }}

  window.__DC_RUST_TOGGLE_MUTE__ = function() {{ return clickAudioControl('mute'); }};
  window.__DC_RUST_TOGGLE_DEAFEN__ = function() {{ return clickAudioControl('deafen'); }};

  // 4. Pause silent background chat GIFs/videos when window is hidden (never touches WebRTC streams)
  document.addEventListener('visibilitychange', function() {{
    if (!document.hidden) return;
    try {{
      const vids = document.querySelectorAll('video');
      for (const v of vids) {{
        if (!v.srcObject && !v.paused) {{
          v.pause();
        }}
      }}
    }} catch (_) {{}}
  }});
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_special_chars_for_js() {
        assert_eq!(js_string_literal("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    }

    #[test]
    fn builds_init_script_with_flags() {
        let script = build_init_script(true, "body { color: red; }");
        assert!(script.contains("window.__DC_RUST_BLOCK_TELEMETRY__ = true;"));
        assert!(script.contains("body { color: red; }"));
    }
}
