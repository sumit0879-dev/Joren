use crate::browser::BrowserState;
use crate::browser_engine::{BrowserEngine, CefBrowserEngine};
use crate::browser_risk::{BrowserActionContext, BrowserRiskDecision, BrowserRiskEngine};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Instant;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub category: String,   // "observation", "navigation", "interaction"
    pub risk_level: String, // "OBSERVE", "LOW_RISK_ACTION", "BLOCKED_FOR_AI"
    pub parameters: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserToolExecutionResult {
    pub success: bool,
    pub tool_name: String,
    pub tab_id: Option<String>,
    pub data: Option<serde_json::Value>,
    pub error: Option<String>,
    pub error_code: Option<String>,
    pub duration_ms: u64,
}

/// Returns the complete catalog of Browser Tool schemas for LLM discovery
pub fn get_browser_tool_definitions() -> Vec<ToolDefinition> {
    vec![
        // --- Observation Tools ---
        ToolDefinition {
            name: "browser_get_tabs".to_string(),
            description: "List all open browser tabs, their URLs, titles, and active status.".to_string(),
            category: "observation".to_string(),
            risk_level: "OBSERVE".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {},
                "required": []
            }),
        },
        ToolDefinition {
            name: "browser_get_active_tab".to_string(),
            description: "Get the currently active browser tab information.".to_string(),
            category: "observation".to_string(),
            risk_level: "OBSERVE".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {},
                "required": []
            }),
        },
        ToolDefinition {
            name: "browser_observe".to_string(),
            description: "Observe the live rendered DOM, semantic regions, headings, forms, links, and interactive elements of a browser tab.".to_string(),
            category: "observation".to_string(),
            risk_level: "OBSERVE".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Identifier of the tab to observe (e.g. 'tab_a')."
                    },
                    "scope": {
                        "type": "string",
                        "enum": ["full_page", "visible_viewport", "region", "element"],
                        "description": "Optional observation scope (default: 'full_page')."
                    }
                },
                "required": ["tab_id"]
            }),
        },
        ToolDefinition {
            name: "browser_screenshot".to_string(),
            description: "Capture a native viewport screenshot of a browser tab.".to_string(),
            category: "observation".to_string(),
            risk_level: "OBSERVE".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Identifier of the tab to screenshot."
                    }
                },
                "required": ["tab_id"]
            }),
        },

        // --- Navigation Tools ---
        ToolDefinition {
            name: "browser_open_url".to_string(),
            description: "Navigate a browser tab to an HTTPS URL or search query. Creates tab if not exists.".to_string(),
            category: "navigation".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab identifier (e.g. 'tab_a')."
                    },
                    "url": {
                        "type": "string",
                        "description": "Target URL (e.g. 'https://example.com') or search term."
                    }
                },
                "required": ["tab_id", "url"]
            }),
        },
        ToolDefinition {
            name: "browser_switch_tab".to_string(),
            description: "Switch active focus to a specific browser tab.".to_string(),
            category: "navigation".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Tab identifier to switch to."
                    }
                },
                "required": ["tab_id"]
            }),
        },
        ToolDefinition {
            name: "browser_close_tab".to_string(),
            description: "Close a browser tab and release its resources.".to_string(),
            category: "navigation".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Tab identifier to close."
                    }
                },
                "required": ["tab_id"]
            }),
        },
        ToolDefinition {
            name: "browser_back".to_string(),
            description: "Navigate back in browser tab history.".to_string(),
            category: "navigation".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab identifier."
                    }
                },
                "required": ["tab_id"]
            }),
        },
        ToolDefinition {
            name: "browser_forward".to_string(),
            description: "Navigate forward in browser tab history.".to_string(),
            category: "navigation".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab identifier."
                    }
                },
                "required": ["tab_id"]
            }),
        },
        ToolDefinition {
            name: "browser_reload".to_string(),
            description: "Reload the current page in a browser tab.".to_string(),
            category: "navigation".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab identifier."
                    }
                },
                "required": ["tab_id"]
            }),
        },

        // --- Interaction Tools ---
        ToolDefinition {
            name: "browser_click".to_string(),
            description: "Click an interactive element identified by its deterministic element_id.".to_string(),
            category: "interaction".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab identifier."
                    },
                    "element_id": {
                        "type": "string",
                        "description": "Target element identifier (from browser_observe, e.g. 'id_search' or 'el_button_...')."
                    }
                },
                "required": ["tab_id", "element_id"]
            }),
        },
        ToolDefinition {
            name: "browser_type".to_string(),
            description: "Type text into an input field or textarea. Strictly rejects password fields for security.".to_string(),
            category: "interaction".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab identifier."
                    },
                    "element_id": {
                        "type": "string",
                        "description": "Target element identifier (from browser_observe)."
                    },
                    "text": {
                        "type": "string",
                        "description": "Text to insert into the input field."
                    },
                    "clear_first": {
                        "type": "boolean",
                        "description": "Whether to clear existing text before typing (default: true)."
                    }
                },
                "required": ["tab_id", "element_id", "text"]
            }),
        },
        ToolDefinition {
            name: "browser_scroll".to_string(),
            description: "Scroll the browser viewport in a specified direction with bounded increment.".to_string(),
            category: "interaction".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab identifier."
                    },
                    "direction": {
                        "type": "string",
                        "enum": ["up", "down", "left", "right", "top", "bottom"],
                        "description": "Direction to scroll."
                    },
                    "amount": {
                        "type": "number",
                        "description": "Scroll step in pixels (bounded between 50 and 1500, default: 350)."
                    }
                },
                "required": ["tab_id", "direction"]
            }),
        },
        ToolDefinition {
            name: "browser_press_key".to_string(),
            description: "Dispatch a key press event from the allowed key enum to the active element.".to_string(),
            category: "interaction".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab identifier."
                    },
                    "key": {
                        "type": "string",
                        "enum": [
                            "Enter", "Escape", "Tab", "Backspace", "Delete",
                            "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight",
                            "Home", "End", "PageUp", "PageDown", "Space"
                        ],
                        "description": "Key to press."
                    }
                },
                "required": ["tab_id", "key"]
            }),
        },
        ToolDefinition {
            name: "browser_focus".to_string(),
            description: "Focus an element on the active page.".to_string(),
            category: "interaction".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab identifier."
                    },
                    "element_id": {
                        "type": "string",
                        "description": "Target element identifier."
                    }
                },
                "required": ["tab_id", "element_id"]
            }),
        },
        ToolDefinition {
            name: "browser_wait".to_string(),
            description: "Wait for a page load, element, url change, or bounded timeout.".to_string(),
            category: "interaction".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab identifier."
                    },
                    "condition": {
                        "type": "string",
                        "enum": ["timeout", "url_changed", "element_present", "text_present", "page_load"],
                        "description": "Condition to wait for."
                    },
                    "target": {
                        "type": "string",
                        "description": "Target value (e.g. expected element_id, text substring, or initial URL)."
                    },
                    "timeout_ms": {
                        "type": "number",
                        "description": "Maximum wait timeout in ms (max 10000ms, default 3000ms)."
                    }
                },
                "required": ["tab_id", "condition"]
            }),
        },

        // --- Phase 5.6A: Browser History & Bookmarks Tools (Part L) ---
        ToolDefinition {
            name: "browser_history_recent".to_string(),
            description: "Retrieve recent browser history entries (newest first).".to_string(),
            category: "storage".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "limit": {
                        "type": "number",
                        "description": "Maximum number of history items to return (default 20, max 100)."
                    }
                }
            }),
        },
        ToolDefinition {
            name: "browser_history_search".to_string(),
            description: "Search browsing history by URL or page title query.".to_string(),
            category: "storage".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Search query matching against history URL or title."
                    },
                    "limit": {
                        "type": "number",
                        "description": "Maximum number of results (default 20, max 100)."
                    }
                },
                "required": ["query"]
            }),
        },
        ToolDefinition {
            name: "browser_history_delete".to_string(),
            description: "Delete a specific browser history record by its ID. Requires operator approval.".to_string(),
            category: "storage".to_string(),
            risk_level: "REQUIRE_APPROVAL".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "id": {
                        "type": "string",
                        "description": "Unique identifier of the history record to delete."
                    }
                },
                "required": ["id"]
            }),
        },
        ToolDefinition {
            name: "browser_history_clear".to_string(),
            description: "Permanently wipe all browser history. High consequence action requiring operator approval.".to_string(),
            category: "storage".to_string(),
            risk_level: "REQUIRE_APPROVAL".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDefinition {
            name: "browser_bookmarks_list".to_string(),
            description: "Retrieve all saved browser bookmarks.".to_string(),
            category: "storage".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDefinition {
            name: "browser_bookmarks_search".to_string(),
            description: "Search saved bookmarks by title or URL.".to_string(),
            category: "storage".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Search term matching title or URL."
                    }
                },
                "required": ["query"]
            }),
        },
        ToolDefinition {
            name: "browser_bookmark_add".to_string(),
            description: "Save a new bookmark with title and URL (only http:// and https:// allowed).".to_string(),
            category: "storage".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "title": {
                        "type": "string",
                        "description": "Bookmark display title."
                    },
                    "url": {
                        "type": "string",
                        "description": "Target web page URL."
                    },
                    "folder_id": {
                        "type": "string",
                        "description": "Optional folder ID to organize bookmark."
                    }
                },
                "required": ["title", "url"]
            }),
        },
        ToolDefinition {
            name: "browser_bookmark_remove".to_string(),
            description: "Remove a saved bookmark by ID. Requires operator confirmation.".to_string(),
            category: "storage".to_string(),
            risk_level: "REQUIRE_APPROVAL".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "id": {
                        "type": "string",
                        "description": "Bookmark ID to remove."
                    }
                },
                "required": ["id"]
            }),
        },
        ToolDefinition {
            name: "browser_bookmark_open".to_string(),
            description: "Open a saved bookmark in a browser tab.".to_string(),
            category: "storage".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target browser tab ID."
                    },
                    "url": {
                        "type": "string",
                        "description": "Bookmark URL to navigate to."
                    }
                },
                "required": ["tab_id", "url"]
            }),
        },

        // --- Phase 5.6B: Download Manager Tools (Step 16) ---
        ToolDefinition {
            name: "browser_downloads_recent".to_string(),
            description: "Retrieve recent browser downloads with progress, file size, destination, and status.".to_string(),
            category: "downloads".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "limit": {
                        "type": "number",
                        "description": "Maximum number of download records to retrieve (default 20, max 50)."
                    }
                }
            }),
        },
        ToolDefinition {
            name: "browser_download_get".to_string(),
            description: "Get detailed progress, status, and metadata for a specific download ID.".to_string(),
            category: "downloads".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "download_id": {
                        "type": "string",
                        "description": "Unique download identifier."
                    }
                },
                "required": ["download_id"]
            }),
        },
        ToolDefinition {
            name: "browser_download_cancel".to_string(),
            description: "Cancel an in-progress file download by download ID.".to_string(),
            category: "downloads".to_string(),
            risk_level: "REQUIRE_APPROVAL".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "download_id": {
                        "type": "string",
                        "description": "Target download ID to cancel."
                    }
                },
                "required": ["download_id"]
            }),
        },
        ToolDefinition {
            name: "browser_download_start".to_string(),
            description: "Start a bounded file download to the safe downloads folder. Requires operator approval.".to_string(),
            category: "downloads".to_string(),
            risk_level: "REQUIRE_APPROVAL".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Originating browser tab ID."
                    },
                    "url": {
                        "type": "string",
                        "description": "HTTP/HTTPS URL of file to download."
                    },
                    "suggested_filename": {
                        "type": "string",
                        "description": "Optional suggested filename for the downloaded file."
                    }
                },
                "required": ["url"]
            }),
        },
        ToolDefinition {
            name: "browser_profiles_list".to_string(),
            description: "List all browser profiles with their IDs, names, types, and active status.".to_string(),
            category: "profiles".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {}
            }),
        },
        ToolDefinition {
            name: "browser_profile_get".to_string(),
            description: "Get detailed metadata for a specific browser profile ID.".to_string(),
            category: "profiles".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "profile_id": {
                        "type": "string",
                        "description": "Unique profile identifier."
                    }
                },
                "required": ["profile_id"]
            }),
        },
        ToolDefinition {
            name: "browser_profile_create".to_string(),
            description: "Create a new isolated browser profile with separate cookies, storage, and cache. Requires operator approval.".to_string(),
            category: "profiles".to_string(),
            risk_level: "REQUIRE_APPROVAL".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name for the new profile."
                    },
                    "profile_type": {
                        "type": "string",
                        "enum": ["USER", "WORK", "RESEARCH", "AGENT_TEMPORARY"],
                        "description": "Type of profile to create."
                    }
                },
                "required": ["name"]
            }),
        },
        ToolDefinition {
            name: "browser_profile_switch".to_string(),
            description: "Switch active browser profile context for future tabs. Requires operator approval.".to_string(),
            category: "profiles".to_string(),
            risk_level: "REQUIRE_APPROVAL".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "profile_id": {
                        "type": "string",
                        "description": "Target profile ID to switch into."
                    }
                },
                "required": ["profile_id"]
            }),
        },
        // Phase 5.6E: Content Blocking & Privacy Policy Tools
        ToolDefinition {
            name: "browser_protection_status".to_string(),
            description: "Get current content blocking, ad-blocking, and privacy protection status and statistics.".to_string(),
            category: "privacy".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Optional tab ID to get per-tab tracker and ad blocking stats."
                    }
                }
            }),
        },
        ToolDefinition {
            name: "browser_site_protection_status".to_string(),
            description: "Check if a specific domain is allowlisted or actively protected by content filtering.".to_string(),
            category: "privacy".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "domain": {
                        "type": "string",
                        "description": "Domain name to check (e.g. example.com)."
                    }
                },
                "required": ["domain"]
            }),
        },
        ToolDefinition {
            name: "browser_site_allow".to_string(),
            description: "Add a domain exception to bypass content blocking on that specific origin. Requires operator approval.".to_string(),
            category: "privacy".to_string(),
            risk_level: "REQUIRE_APPROVAL".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "domain": {
                        "type": "string",
                        "description": "Domain to allowlist (e.g. example.com)."
                    }
                },
                "required": ["domain"]
            }),
        },
        ToolDefinition {
            name: "browser_site_disallow".to_string(),
            description: "Remove a domain from the privacy allowlist and resume active blocking. Requires operator approval.".to_string(),
            category: "privacy".to_string(),
            risk_level: "REQUIRE_APPROVAL".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "domain": {
                        "type": "string",
                        "description": "Domain to remove from allowlist."
                    }
                },
                "required": ["domain"]
            }),
        },
        // Phase 5.6F-A: Advanced Utilities Tools
        ToolDefinition {
            name: "browser_find".to_string(),
            description: "Find text query within the current page DOM and scroll to match.".to_string(),
            category: "utilities".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab ID."
                    },
                    "query": {
                        "type": "string",
                        "description": "Text to find in page."
                    },
                    "forward": {
                        "type": "boolean",
                        "description": "Search direction (true for next, false for previous)."
                    },
                    "case_sensitive": {
                        "type": "boolean",
                        "description": "Whether to perform case-sensitive search."
                    }
                },
                "required": ["tab_id", "query"]
            }),
        },
        ToolDefinition {
            name: "browser_zoom".to_string(),
            description: "Adjust zoom scale of the target tab (range 0.5 to 2.0).".to_string(),
            category: "utilities".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab ID."
                    },
                    "level": {
                        "type": "number",
                        "description": "Zoom factor (e.g. 1.0 = 100%, 1.25 = 125%, 0.8 = 80%)."
                    }
                },
                "required": ["tab_id", "level"]
            }),
        },
        ToolDefinition {
            name: "browser_print".to_string(),
            description: "Initiate print dialog for the target tab. Requires operator approval.".to_string(),
            category: "utilities".to_string(),
            risk_level: "REQUIRE_APPROVAL".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab ID to print."
                    }
                },
                "required": ["tab_id"]
            }),
        },
        // Phase 5.6F-B: Save Page + Reader Mode Tools
        ToolDefinition {
            name: "browser_reader_mode_enter".to_string(),
            description: "Extract clean readable article content and enter Reader Mode for the target tab.".to_string(),
            category: "reader".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab ID."
                    }
                },
                "required": ["tab_id"]
            }),
        },
        ToolDefinition {
            name: "browser_reader_mode_exit".to_string(),
            description: "Exit Reader Mode and return to the live web view for the target tab.".to_string(),
            category: "reader".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab ID."
                    }
                },
                "required": ["tab_id"]
            }),
        },
        ToolDefinition {
            name: "browser_reader_mode_get".to_string(),
            description: "Retrieve extracted reader document for the target tab if active.".to_string(),
            category: "reader".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab ID."
                    }
                },
                "required": ["tab_id"]
            }),
        },
        ToolDefinition {
            name: "browser_save_page".to_string(),
            description: "Save a sanitized offline HTML snapshot of the target tab to downloads. Requires operator approval.".to_string(),
            category: "save".to_string(),
            risk_level: "REQUIRE_APPROVAL".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab ID."
                    },
                    "custom_filename": {
                        "type": "string",
                        "description": "Optional custom filename (e.g. 'article_backup.html')."
                    }
                },
                "required": ["tab_id"]
            }),
        },
        // Phase 5.6F-C: Tab Groups & Advanced Tab Management Tools
        ToolDefinition {
            name: "browser_tab_groups_list".to_string(),
            description: "List all tab groups in current or specified profile.".to_string(),
            category: "tab_groups".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "profile_id": {
                        "type": "string",
                        "description": "Optional profile ID to filter groups."
                    }
                }
            }),
        },
        ToolDefinition {
            name: "browser_tab_group_create".to_string(),
            description: "Create a new named and color-coded tab group within the active profile.".to_string(),
            category: "tab_groups".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Name for the tab group."
                    },
                    "color": {
                        "type": "string",
                        "enum": ["blue", "purple", "green", "yellow", "orange", "red", "gray"],
                        "description": "Color identifier for the group header pill."
                    },
                    "profile_id": {
                        "type": "string",
                        "description": "Optional profile ID (defaults to active profile)."
                    }
                },
                "required": ["name"]
            }),
        },
        ToolDefinition {
            name: "browser_tab_group_rename".to_string(),
            description: "Rename or recolor an existing tab group.".to_string(),
            category: "tab_groups".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "group_id": {
                        "type": "string",
                        "description": "Target tab group ID."
                    },
                    "name": {
                        "type": "string",
                        "description": "New name for the tab group."
                    },
                    "color": {
                        "type": "string",
                        "enum": ["blue", "purple", "green", "yellow", "orange", "red", "gray"],
                        "description": "Optional updated color identifier."
                    }
                },
                "required": ["group_id", "name"]
            }),
        },
        ToolDefinition {
            name: "browser_tab_group_delete".to_string(),
            description: "Delete a tab group. Tabs inside become ungrouped and are NOT closed. Requires approval.".to_string(),
            category: "tab_groups".to_string(),
            risk_level: "REQUIRE_APPROVAL".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "group_id": {
                        "type": "string",
                        "description": "Target tab group ID to delete."
                    }
                },
                "required": ["group_id"]
            }),
        },
        ToolDefinition {
            name: "browser_tab_group_move_tab".to_string(),
            description: "Move an open tab into a tab group of the same profile.".to_string(),
            category: "tab_groups".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab ID to move."
                    },
                    "group_id": {
                        "type": "string",
                        "description": "Destination tab group ID."
                    }
                },
                "required": ["tab_id", "group_id"]
            }),
        },
        ToolDefinition {
            name: "browser_tab_group_remove_tab".to_string(),
            description: "Remove a tab from its group into the ungrouped tab area.".to_string(),
            category: "tab_groups".to_string(),
            risk_level: "LOW_RISK_ACTION".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "tab_id": {
                        "type": "string",
                        "description": "Target tab ID to ungroup."
                    }
                },
                "required": ["tab_id"]
            }),
        },
    ]
}

/// Executes a Browser Tool call deterministically through the Browser Core (with legacy standalone risk evaluation)
pub async fn execute_browser_tool(
    app: AppHandle,
    tool_name: &str,
    args: &serde_json::Value,
    state: tauri::State<'_, BrowserState>,
) -> Result<BrowserToolExecutionResult, String> {
    execute_browser_tool_internal(app, tool_name, args, state, false).await
}

/// Executes a Browser Tool call that has already been authorized by the centralized PolicyEngine in the Universal Tool Runtime
pub async fn execute_browser_tool_authorized(
    app: AppHandle,
    tool_name: &str,
    args: &serde_json::Value,
    state: tauri::State<'_, BrowserState>,
) -> Result<BrowserToolExecutionResult, String> {
    execute_browser_tool_internal(app, tool_name, args, state, true).await
}

async fn execute_browser_tool_internal(
    app: AppHandle,
    tool_name: &str,
    args: &serde_json::Value,
    state: tauri::State<'_, BrowserState>,
    pre_authorized: bool,
) -> Result<BrowserToolExecutionResult, String> {
    let start = Instant::now();

    // Phase 5.3: Centralized Host-Enforced Risk & Safety Assessment
    let target_tab_id = args
        .get("tab_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    // Phase 5.5: Human <-> AI Control Ownership & Takeover Verification (Step 9)
    if !target_tab_id.is_empty() {
        if let Err(ctrl_err) = crate::browser_control::GLOBAL_CONTROL_MGR
            .verify_ai_action_permitted(&target_tab_id, tool_name)
        {
            return Ok(BrowserToolExecutionResult {
                success: false,
                tool_name: tool_name.to_string(),
                tab_id: Some(target_tab_id),
                data: None,
                error: Some(ctrl_err),
                error_code: Some("CONTROL_TAKEOVER_BLOCKED".to_string()),
                duration_ms: start.elapsed().as_millis() as u64,
            });
        }
    }

    // Evaluate standalone risk check only when not pre-authorized by PolicyEngine
    if !pre_authorized {
        let action_url = args
            .get("url")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let action_title = args
            .get("title")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let action_element_id = args
            .get("element_id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let action_element_tag = args
            .get("element_tag")
            .or_else(|| args.get("tag"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let action_element_role = args
            .get("element_role")
            .or_else(|| args.get("role"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let action_element_text = args
            .get("element_text")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let action_aria_label = args
            .get("element_aria_label")
            .or_else(|| args.get("aria_label"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let action_href = args
            .get("element_href")
            .or_else(|| args.get("href"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let action_input_type = args
            .get("input_type")
            .or_else(|| args.get("type"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let action_placeholder = args
            .get("placeholder")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let action_text_to_type = args
            .get("text")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let action_is_password = args
            .get("is_password")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            || action_input_type
                .as_deref()
                .map(|t| t.trim().eq_ignore_ascii_case("password"))
                .unwrap_or(false);
        let action_form_action = args
            .get("form_action")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let action_form_method = args
            .get("form_method")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let action_parent_region = args
            .get("parent_region")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let risk_ctx = BrowserActionContext {
            tool_name: tool_name.to_string(),
            tab_id: target_tab_id.clone(),
            url: action_url,
            title: action_title,
            element_id: action_element_id,
            element_tag: action_element_tag,
            element_role: action_element_role,
            element_text: action_element_text,
            element_aria_label: action_aria_label,
            element_href: action_href,
            input_type: action_input_type,
            placeholder: action_placeholder,
            text_to_type: action_text_to_type,
            is_password: action_is_password,
            form_action: action_form_action,
            form_method: action_form_method,
            parent_region: action_parent_region,
        };

        let assessment = BrowserRiskEngine::assess_risk(&risk_ctx);
        BrowserRiskEngine::record_audit_log(
            None,
            tool_name.to_string(),
            target_tab_id.clone(),
            &assessment,
        );

        if assessment.decision == BrowserRiskDecision::Block {
            return Ok(BrowserToolExecutionResult {
                success: false,
                tool_name: tool_name.to_string(),
                tab_id: if target_tab_id.is_empty() {
                    None
                } else {
                    Some(target_tab_id)
                },
                data: None,
                error: Some(assessment.user_explanation),
                error_code: Some(assessment.policy_code),
                duration_ms: start.elapsed().as_millis() as u64,
            });
        }

        if assessment.decision == BrowserRiskDecision::RequireApproval {
            let approval_id =
                BrowserRiskEngine::create_pending_approval(None, risk_ctx, assessment.clone());
            return Ok(BrowserToolExecutionResult {
                success: false,
                tool_name: tool_name.to_string(),
                tab_id: if target_tab_id.is_empty() {
                    None
                } else {
                    Some(target_tab_id)
                },
                data: Some(json!({
                    "approval_required": true,
                    "approval_id": approval_id,
                    "policy_code": assessment.policy_code
                })),
                error: Some(format!("REQUIRE_APPROVAL: {}", assessment.user_explanation)),
                error_code: Some("REQUIRE_APPROVAL".to_string()),
                duration_ms: start.elapsed().as_millis() as u64,
            });
        }
    }

    let engine = CefBrowserEngine::new();

    match tool_name {
        "browser_get_tabs" => {
            let state_val = engine.get_state()?;
            let tabs = state_val.get("tabs").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let active_id = state_val.get("active_tab_id").and_then(|v| v.as_str()).map(|s| s.to_string());
            let tabs_json = json!({
                "tabs": tabs,
                "active_tab_id": active_id,
                "total_tabs": tabs.len()
            });
            Ok(BrowserToolExecutionResult {
                success: true,
                tool_name: tool_name.to_string(),
                tab_id: active_id,
                data: Some(tabs_json),
                error: None,
                error_code: None,
                duration_ms: start.elapsed().as_millis() as u64,
            })
        }

        "browser_get_active_tab" => {
            let state_val = engine.get_state()?;
            let active_id = state_val.get("active_tab_id").and_then(|v| v.as_str());
            let tabs = state_val.get("tabs").and_then(|v| v.as_array());
            let active = if let (Some(aid), Some(t_arr)) = (active_id, tabs) {
                t_arr.iter().find(|t| t.get("id").and_then(|id| id.as_str()) == Some(aid)).cloned()
            } else {
                None
            };
            if let Some(tab) = active {
                let tid = tab.get("id").and_then(|id| id.as_str()).map(|s| s.to_string());
                Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: tid,
                    data: Some(tab),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                })
            } else {
                Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some("No active browser tab found.".to_string()),
                    error_code: Some("NO_ACTIVE_TAB".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                })
            }
        }

        "browser_observe" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;

            match engine.observe(tab_id) {
                Ok(obs) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(obs),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("OBSERVATION_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_screenshot" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;

            match engine.screenshot(tab_id) {
                Ok(res) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(res),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("SCREENSHOT_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_open_url" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'url'.".to_string())?;

            match engine.create_tab(Some(tab_id), Some(url)) {
                Ok(tab) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(tab),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("NAVIGATION_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_switch_tab" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;

            match engine.switch_tab(tab_id) {
                Ok(tab) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(tab),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("SWITCH_TAB_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_close_tab" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;

            match engine.close_tab(tab_id) {
                Ok(next_tab) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(json!({
                        "closed_tab_id": tab_id,
                        "next_active_tab": next_tab,
                    })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("CLOSE_TAB_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_back" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;

            match crate::cef::tabs::go_back(&json!({ "tabId": tab_id })) {
                Ok(_) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(json!({ "tab_id": tab_id, "action": "back" })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("BACK_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_forward" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;

            match crate::cef::tabs::go_forward(&json!({ "tabId": tab_id })) {
                Ok(_) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(json!({ "tab_id": tab_id, "action": "forward" })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("FORWARD_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_reload" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;

            match crate::cef::tabs::reload(&json!({ "tabId": tab_id })) {
                Ok(_) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(json!({ "tab_id": tab_id, "action": "reload" })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("RELOAD_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_click" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;
            let element_id = args
                .get("element_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'element_id'.".to_string())?;

            match engine.click(tab_id, element_id) {
                Ok(res) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(res),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("CLICK_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_type" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;
            let element_id = args
                .get("element_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'element_id'.".to_string())?;
            let text = args
                .get("text")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'text'.".to_string())?;
            let clear_first = args
                .get("clear_first")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);

            // Bounded input validation
            if text.len() > 5000 {
                return Err(
                    "INPUT_TOO_LARGE: Type text exceeds maximum bounded length (5000 characters)."
                        .to_string(),
                );
            }

            match engine.type_text(tab_id, element_id, text, clear_first) {
                Ok(res) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(res),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("TYPE_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_scroll" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;
            let direction = args
                .get("direction")
                .and_then(|v| v.as_str())
                .unwrap_or("down");
            let amount = args
                .get("amount")
                .and_then(|v| v.as_i64())
                .map(|n| n as i32)
                .unwrap_or(300);
            let (dx, dy) = match direction {
                "up" => (0, -amount),
                "down" => (0, amount),
                "left" => (-amount, 0),
                "right" => (amount, 0),
                _ => (0, amount),
            };

            match engine.scroll(tab_id, dx, dy) {
                Ok(res) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(res),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("SCROLL_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_press_key" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;
            let key = args
                .get("key")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'key'.".to_string())?;

            match engine.press_key(tab_id, key) {
                Ok(res) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(res),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("KEY_PRESS_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_focus" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;
            let element_id = args
                .get("element_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'element_id'.".to_string())?;

            match engine.focus_element(tab_id, element_id) {
                Ok(res) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(res),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("FOCUS_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_wait" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;

            match crate::cef::tabs::wait_for_condition(args) {
                Ok(res) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(res),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("WAIT_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        // --- Phase 5.6A: Browser History & Bookmarks Tool Execution ---
        "browser_history_recent" => {
            let limit = args.get("limit").and_then(|v| v.as_u64()).map(|u| u as u32);
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            match crate::db::get_recent_browser_history(&conn, limit) {
                Ok(entries) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!({ "count": entries.len(), "entries": entries })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e.to_string()),
                    error_code: Some("DB_ERROR".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_history_search" => {
            let query = args
                .get("query")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'query'.".to_string())?;
            let limit = args.get("limit").and_then(|v| v.as_u64()).map(|u| u as u32);
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            match crate::db::search_browser_history(&conn, query, limit) {
                Ok(entries) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(
                        json!({ "query": query, "count": entries.len(), "entries": entries }),
                    ),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e.to_string()),
                    error_code: Some("DB_ERROR".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_history_delete" => {
            let id = args
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'id'.".to_string())?;
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            match crate::db::delete_browser_history_entry(&conn, id) {
                Ok(deleted) => Ok(BrowserToolExecutionResult {
                    success: deleted,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!({ "id": id, "deleted": deleted })),
                    error: if deleted {
                        None
                    } else {
                        Some("Record not found".to_string())
                    },
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e.to_string()),
                    error_code: Some("DB_ERROR".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_history_clear" => {
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            match crate::db::clear_browser_history(&conn) {
                Ok(count) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!({ "cleared_count": count })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e.to_string()),
                    error_code: Some("DB_ERROR".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_bookmarks_list" => {
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            match crate::db::get_all_browser_bookmarks(&conn) {
                Ok(bookmarks) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!({ "count": bookmarks.len(), "bookmarks": bookmarks })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e.to_string()),
                    error_code: Some("DB_ERROR".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_bookmarks_search" => {
            let query = args
                .get("query")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'query'.".to_string())?;
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            match crate::db::search_browser_bookmarks(&conn, query) {
                Ok(bookmarks) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(
                        json!({ "query": query, "count": bookmarks.len(), "bookmarks": bookmarks }),
                    ),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e.to_string()),
                    error_code: Some("DB_ERROR".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_bookmark_add" => {
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'title'.".to_string())?;
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'url'.".to_string())?;
            let folder_id = args.get("folder_id").and_then(|v| v.as_str());

            let url_trimmed = url.trim();
            let url_lower = url_trimmed.to_lowercase();
            if !url_lower.starts_with("http://") && !url_lower.starts_with("https://") {
                return Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(
                        "INVALID_URL: Only standard http:// and https:// URLs can be bookmarked."
                            .to_string(),
                    ),
                    error_code: Some("INVALID_URL_SCHEME".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                });
            }

            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            match crate::db::add_browser_bookmark(&conn, title, url_trimmed, folder_id, None) {
                Ok(bm) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!(bm)),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e.to_string()),
                    error_code: Some("DB_ERROR".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_bookmark_remove" => {
            let id = args
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'id'.".to_string())?;
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            match crate::db::delete_browser_bookmark(&conn, id) {
                Ok(deleted) => Ok(BrowserToolExecutionResult {
                    success: deleted,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!({ "id": id, "deleted": deleted })),
                    error: if deleted {
                        None
                    } else {
                        Some("Bookmark not found".to_string())
                    },
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e.to_string()),
                    error_code: Some("DB_ERROR".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_bookmark_open" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'url'.".to_string())?;

            match engine.navigate(tab_id, url) {
                Ok(loaded_url) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(json!({ "url": loaded_url })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("NAVIGATION_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        // --- Phase 5.6B: Download Manager Tools (Step 16) ---
        "browser_downloads_recent" => {
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .map(|n| n as u32)
                .unwrap_or(20);
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "Database state not initialized.".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            let res =
                crate::db::list_browser_downloads(&conn, Some(limit)).map_err(|e| e.to_string())?;

            Ok(BrowserToolExecutionResult {
                success: true,
                tool_name: tool_name.to_string(),
                tab_id: None,
                data: Some(json!({ "downloads": res, "count": res.len() })),
                error: None,
                error_code: None,
                duration_ms: start.elapsed().as_millis() as u64,
            })
        }

        "browser_download_get" => {
            let download_id = args
                .get("download_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'download_id'.".to_string())?;
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "Database state not initialized.".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            let res =
                crate::db::get_browser_download(&conn, download_id).map_err(|e| e.to_string())?;

            Ok(BrowserToolExecutionResult {
                success: res.is_some(),
                tool_name: tool_name.to_string(),
                tab_id: None,
                data: Some(json!({ "download": res })),
                error: if res.is_none() {
                    Some("Download record not found.".to_string())
                } else {
                    None
                },
                error_code: if res.is_none() {
                    Some("DOWNLOAD_NOT_FOUND".to_string())
                } else {
                    None
                },
                duration_ms: start.elapsed().as_millis() as u64,
            })
        }

        "browser_download_cancel" => {
            let download_id = args
                .get("download_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'download_id'.".to_string())?;
            let cancelled =
                crate::browser_download::GLOBAL_DOWNLOAD_MGR.cancel_download(download_id);

            Ok(BrowserToolExecutionResult {
                success: true,
                tool_name: tool_name.to_string(),
                tab_id: None,
                data: Some(json!({ "cancelled": cancelled, "download_id": download_id })),
                error: None,
                error_code: None,
                duration_ms: start.elapsed().as_millis() as u64,
            })
        }

        "browser_download_start" => {
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'url'.".to_string())?;
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let suggested_filename = args
                .get("suggested_filename")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            match crate::browser_download::GLOBAL_DOWNLOAD_MGR.start_download(
                app,
                url.to_string(),
                tab_id.clone(),
                suggested_filename,
            ) {
                Ok(rec) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id,
                    data: Some(json!({ "download": rec })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id,
                    data: None,
                    error: Some(e),
                    error_code: Some("DOWNLOAD_START_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_profiles_list" => {
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            match crate::db::list_browser_profiles(&conn) {
                Ok(profiles) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!({ "profiles": profiles })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e.to_string()),
                    error_code: Some("DB_ERROR".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_profile_get" => {
            let profile_id = args
                .get("profile_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'profile_id'.".to_string())?;
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            match crate::db::get_browser_profile(&conn, profile_id) {
                Ok(profile) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!({ "profile": profile })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e.to_string()),
                    error_code: Some("DB_ERROR".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_profile_create" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'name'.".to_string())?;
            let profile_type = args
                .get("profile_type")
                .and_then(|v| v.as_str())
                .unwrap_or("USER");
            match crate::browser_profile::GLOBAL_PROFILE_MGR.create_profile(
                &app,
                name,
                profile_type,
                None,
            ) {
                Ok(profile) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!({ "profile": profile })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e),
                    error_code: Some("PROFILE_CREATE_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_profile_switch" => {
            let profile_id = args
                .get("profile_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'profile_id'.".to_string())?;
            match crate::browser_profile::GLOBAL_PROFILE_MGR.switch_profile(&app, profile_id) {
                Ok(profile) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!({ "active_profile": profile })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e),
                    error_code: Some("PROFILE_SWITCH_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        // Phase 5.6E: Privacy & Content Blocking Tool Execution
        "browser_protection_status" => {
            let tab_id = args.get("tab_id").and_then(|v| v.as_str());
            let stats =
                tab_id.map(|tid| crate::browser_privacy::GLOBAL_POLICY_ENGINE.get_tab_stats(tid));
            let db_state = app.try_state::<crate::db::DbState>();
            let settings = if let Some(dbs) = db_state {
                if let Ok(conn) = dbs.conn.lock() {
                    crate::db::get_browser_privacy_settings(&conn, "global").ok()
                } else {
                    None
                }
            } else {
                None
            };

            Ok(BrowserToolExecutionResult {
                success: true,
                tool_name: tool_name.to_string(),
                tab_id: tab_id.map(|s| s.to_string()),
                data: Some(json!({
                    "enabled": settings.as_ref().map(|s| s.enabled).unwrap_or(true),
                    "block_ads": settings.as_ref().map(|s| s.block_ads).unwrap_or(true),
                    "block_trackers": settings.as_ref().map(|s| s.block_trackers).unwrap_or(true),
                    "tab_stats": stats,
                })),
                error: None,
                error_code: None,
                duration_ms: start.elapsed().as_millis() as u64,
            })
        }

        "browser_site_protection_status" => {
            let domain = args
                .get("domain")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'domain'.".to_string())?;
            let clean = domain.trim().to_lowercase();
            let db_state = app.try_state::<crate::db::DbState>();
            let mut is_allowlisted = false;
            if let Some(dbs) = db_state {
                if let Ok(conn) = dbs.conn.lock() {
                    if let Ok(list) = crate::db::list_browser_privacy_allowlist(&conn, None) {
                        is_allowlisted = list.iter().any(|a| a.domain == clean);
                    }
                }
            }

            Ok(BrowserToolExecutionResult {
                success: true,
                tool_name: tool_name.to_string(),
                tab_id: None,
                data: Some(json!({
                    "domain": clean,
                    "is_allowlisted": is_allowlisted,
                    "protection_active": !is_allowlisted,
                })),
                error: None,
                error_code: None,
                duration_ms: start.elapsed().as_millis() as u64,
            })
        }

        "browser_site_allow" => {
            let domain = args
                .get("domain")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'domain'.".to_string())?;
            let clean = domain.trim().to_lowercase();
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "Database state not available".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            crate::db::add_browser_privacy_allowlist(&conn, &clean, "global")
                .map_err(|e| e.to_string())?;

            Ok(BrowserToolExecutionResult {
                success: true,
                tool_name: tool_name.to_string(),
                tab_id: None,
                data: Some(json!({
                    "domain": clean,
                    "status": "ALLOWLISTED",
                    "message": format!("Domain '{}' added to privacy allowlist.", clean)
                })),
                error: None,
                error_code: None,
                duration_ms: start.elapsed().as_millis() as u64,
            })
        }

        "browser_site_disallow" => {
            let domain = args
                .get("domain")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'domain'.".to_string())?;
            let clean = domain.trim().to_lowercase();
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "Database state not available".to_string())?;
            let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
            let removed = crate::db::remove_browser_privacy_allowlist(&conn, &clean, None)
                .map_err(|e| e.to_string())?;

            Ok(BrowserToolExecutionResult {
                success: true,
                tool_name: tool_name.to_string(),
                tab_id: None,
                data: Some(json!({
                    "domain": clean,
                    "removed": removed,
                    "status": "PROTECTED",
                    "message": format!("Domain '{}' removed from allowlist. Protection resumed.", clean)
                })),
                error: None,
                error_code: None,
                duration_ms: start.elapsed().as_millis() as u64,
            })
        }

        // Phase 5.6F-A: Advanced Utilities Execution
        "browser_find" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;
            let query = args
                .get("query")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'query'.".to_string())?;
            let forward = args.get("forward").and_then(|v| v.as_bool()).unwrap_or(true);

            match engine.find_in_page(tab_id, query, forward) {
                Ok(res) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(json!({ "find_result": res })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("FIND_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_zoom" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;
            let level = args
                .get("level")
                .and_then(|v| v.as_f64())
                .ok_or_else(|| "Missing required parameter 'level'.".to_string())?;

            match engine.zoom_set(tab_id, level) {
                Ok(applied_level) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(json!({ "zoom_level": applied_level })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("ZOOM_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_print" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;

            match engine.print_tab(tab_id) {
                Ok(ok) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(json!({ "status": "PRINT_INITIATED", "result": ok })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("PRINT_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        // Phase 5.6F-B: Save Page & Reader Mode Execution
        "browser_reader_mode_enter" => {
            match crate::cef::tabs::reader_mode_enter(args) {
                Ok(doc) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: args.get("tab_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    data: Some(json!({ "reader_document": doc })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: args.get("tab_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("READER_ENTER_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_reader_mode_exit" => {
            match crate::cef::tabs::reader_mode_exit(args) {
                Ok(ok) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: args.get("tab_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    data: Some(json!({ "status": "READER_MODE_EXITED" })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: args.get("tab_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("READER_EXIT_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_reader_mode_get" => {
            match crate::cef::tabs::reader_mode_get(args) {
                Ok(doc_opt) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: args.get("tab_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    data: Some(json!({ "reader_document": doc_opt })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: args.get("tab_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("READER_GET_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_save_page" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;
            let custom_filename = args
                .get("custom_filename")
                .or_else(|| args.get("path"))
                .and_then(|v| v.as_str())
                .unwrap_or("saved_page.html");

            match engine.save_page_html(tab_id, custom_filename) {
                Ok(path) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(json!({ "saved_file_path": path })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("SAVE_PAGE_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        // --- Phase 5.6F-C: Tab Groups Tool Execution ---
        "browser_tab_groups_list" => {
            let profile_id = args
                .get("profile_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;

            match crate::browser::browser_tab_group_list(profile_id, db_state).await {
                Ok(groups) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!({ "groups": groups })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e),
                    error_code: Some("LIST_GROUPS_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_tab_group_create" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'name'.".to_string())?;
            let color = args
                .get("color")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let profile_id = args
                .get("profile_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;

            match crate::browser::browser_tab_group_create(
                name.to_string(),
                profile_id,
                color,
                db_state,
                state,
            )
            .await
            {
                Ok(group) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!({ "tab_group": group })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e),
                    error_code: Some("CREATE_GROUP_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_tab_group_rename" => {
            let group_id = args
                .get("group_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'group_id'.".to_string())?;
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'name'.".to_string())?;
            let color = args
                .get("color")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;

            match crate::browser::browser_tab_group_rename(
                group_id.to_string(),
                name.to_string(),
                color,
                db_state,
            )
            .await
            {
                Ok(group) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!({ "tab_group": group })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e),
                    error_code: Some("RENAME_GROUP_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_tab_group_delete" => {
            let group_id = args
                .get("group_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'group_id'.".to_string())?;
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;

            match crate::browser::browser_tab_group_delete(group_id.to_string(), db_state, state)
                .await
            {
                Ok(ok) => Ok(BrowserToolExecutionResult {
                    success: ok,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: Some(json!({ "deleted": ok, "group_id": group_id })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: None,
                    data: None,
                    error: Some(e),
                    error_code: Some("DELETE_GROUP_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_tab_group_move_tab" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;
            let group_id = args
                .get("group_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'group_id'.".to_string())?;
            let db_state = app
                .try_state::<crate::db::DbState>()
                .ok_or_else(|| "DB_UNAVAILABLE: Database state is not loaded.".to_string())?;

            match crate::browser::browser_tab_group_move_tab(
                tab_id.to_string(),
                group_id.to_string(),
                db_state,
                state,
            )
            .await
            {
                Ok(tab) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(json!({ "tab": tab })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("MOVE_TO_GROUP_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_tab_group_remove_tab" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;

            match crate::browser::browser_tab_group_remove_tab(tab_id.to_string(), state).await {
                Ok(tab) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(json!({ "tab": tab })),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("REMOVE_FROM_GROUP_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_new_tab" => {
            let initial_url = args
                .get("url")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| {
                    static NEXT_TAB_SEQ: std::sync::atomic::AtomicU64 =
                        std::sync::atomic::AtomicU64::new(1);
                    let seq = NEXT_TAB_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    format!(
                        "tab_{}_{}",
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_millis(),
                        seq
                    )
                });

            match engine.create_tab(Some(&tab_id), initial_url.as_deref()) {
                Ok(tab) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id),
                    data: Some(tab),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id),
                    data: None,
                    error: Some(e),
                    error_code: Some("NEW_TAB_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_select_option" => {
            let tab_id = args
                .get("tab_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'tab_id'.".to_string())?;
            let element_id = args
                .get("element_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'element_id'.".to_string())?;
            let value = args
                .get("value")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Missing required parameter 'value'.".to_string())?;

            match engine.select_option(tab_id, element_id, value) {
                Ok(res) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: Some(res),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: Some(tab_id.to_string()),
                    data: None,
                    error: Some(e),
                    error_code: Some("SELECT_OPTION_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        "browser_snapshot"
        | "browser_get_html"
        | "browser_extract_text"
        | "browser_query_selector"
        | "browser_execute_script"
        | "browser_hover"
        | "browser_scroll_into_view"
        | "browser_highlight"
        | "browser_fill_form"
        | "browser_drag_drop"
        | "browser_upload_file"
        | "browser_handle_dialog"
        | "browser_save_pdf"
        | "browser_get_cookies"
        | "browser_set_cookie"
        | "browser_clear_cookies"
        | "browser_get_storage"
        | "browser_set_storage"
        | "browser_clear_storage"
        | "browser_emulate_device"
        | "browser_emulate_media"
        | "browser_set_offline" => {
            let op = tool_name.strip_prefix("browser_").unwrap_or(tool_name);
            let tab_id_opt = args.get("tab_id").and_then(|v| v.as_str()).map(|s| s.to_string());
            match crate::cef::tabs::execute_playwright_op(op, args) {
                Ok(res) => Ok(BrowserToolExecutionResult {
                    success: true,
                    tool_name: tool_name.to_string(),
                    tab_id: tab_id_opt,
                    data: Some(res),
                    error: None,
                    error_code: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
                Err(e) => Ok(BrowserToolExecutionResult {
                    success: false,
                    tool_name: tool_name.to_string(),
                    tab_id: tab_id_opt,
                    data: None,
                    error: Some(e),
                    error_code: Some("PLAYWRIGHT_OP_FAILED".to_string()),
                    duration_ms: start.elapsed().as_millis() as u64,
                }),
            }
        }

        _ => Err(format!(
            "UNKNOWN_BROWSER_TOOL: Tool '{}' is not registered in the Browser Tool Layer.",
            tool_name
        )),
    }
}

// -----------------------------------------------------------------------------
// Tauri Command Exposing Browser Tool Layer
// -----------------------------------------------------------------------------

#[tauri::command]
pub async fn browser_get_tool_definitions_cmd() -> Result<Vec<ToolDefinition>, String> {
    Ok(get_browser_tool_definitions())
}

#[tauri::command]
pub async fn browser_execute_tool_cmd(
    app: AppHandle,
    tool_name: String,
    arguments: serde_json::Value,
    state: tauri::State<'_, BrowserState>,
) -> Result<BrowserToolExecutionResult, String> {
    execute_browser_tool(app, &tool_name, &arguments, state).await
}
