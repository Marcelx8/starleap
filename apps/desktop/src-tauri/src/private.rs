//! Windows the AI never gets: banks and payment sites, password managers,
//! private browsing, and what the user adds in Settings. One rule for every
//! way a window reaches a model (the accessibility tree, pictures, window
//! titles) and for every click and key it sends back.
//!
//! This file decides from names alone. `address` reads the web address a
//! browser shows, and `guard` puts the two together for a real window. When a
//! browser's address can't be read the window stays private and the note says
//! why, so a page is never let through on a guess.

use crate::address::Page;
use std::sync::RwLock;

/// How every note about a private window starts.
pub const NOTE: &str = "That window is private";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Vault,
    Bank,
    Browsing,
    Yours,
    Unread,
}

impl Why {
    /// What the user and the AI are both told. Never the title or the site.
    pub fn note(self) -> String {
        let why = match self {
            Why::Vault => "it's a password manager",
            Why::Bank => "it's a bank or payment site",
            Why::Browsing => "it's a private browsing window",
            Why::Yours => "it's on the user's own list",
            Why::Unread => {
                "its web address couldn't be read, so it could be a bank or payment site"
            }
        };
        format!(
            "{NOTE}: {why}. {} doesn't show it to the AI, or click or type in it for the AI. The user can change this in Settings, under Screen.",
            env!("APP_NAME")
        )
    }

    /// A few words for a list the user picks from.
    pub fn short(self) -> &'static str {
        match self {
            Why::Vault => "password manager",
            Why::Bank => "bank or payment site",
            Why::Browsing => "private browsing",
            Why::Yours => "on your list",
            Why::Unread => "address can't be read",
        }
    }
}

/// Whether an error is a note about a private window.
pub fn is_note(e: &str) -> bool {
    e.contains(NOTE)
}

/// What the user chose in Settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    pub on: bool,
    /// Their own additions, one app, site or part of a title each.
    pub own: Vec<String>,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            on: true,
            own: Vec::new(),
        }
    }
}

static RULES: RwLock<Rules> = RwLock::new(Rules {
    on: true,
    own: Vec::new(),
});

/// Take over what Settings says, at the start and on every save.
pub fn set_rules(on: bool, own: &[String]) {
    *RULES.write().unwrap_or_else(|e| e.into_inner()) = Rules {
        on,
        own: own.to_vec(),
    };
}

fn rules() -> Rules {
    RULES.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// An error with the note when the window is one the AI doesn't get.
pub fn guard(id: i64) -> Result<(), String> {
    match why(id) {
        Some(w) => Err(w.note()),
        None => Ok(()),
    }
}

/// Why a window is private, if it is.
pub fn why(id: i64) -> Option<Why> {
    let rules = rules();
    if !rules.on {
        return None;
    }
    let (title, app) = crate::capture::names_of_window(id);
    judge(&title, &app, &rules, || crate::address::read(id))
}

/// The rule itself. `page` is asked for only when the names alone don't
/// settle it and the window is a browser's, because reading it takes time.
pub fn judge(title: &str, app: &str, rules: &Rules, page: impl FnOnce() -> Page) -> Option<Why> {
    if !rules.on {
        return None;
    }
    if is_vault(title, app) {
        return Some(Why::Vault);
    }
    if rules.own.iter().any(|o| own_names(o, title, app)) {
        return Some(Why::Yours);
    }
    if !is_browser(app) {
        return None;
    }
    if private_browsing(title) {
        return Some(Why::Browsing);
    }
    let page = page();
    if page.private || page.name.as_deref().is_some_and(private_browsing) {
        return Some(Why::Browsing);
    }
    // A password manager's extension opened as a tab: its address is only a
    // number, so its title has to say.
    if page.shown.iter().any(|a| a.contains("-extension://")) {
        let t = plain(title);
        if VAULTS.iter().any(|v| t.contains(v)) {
            return Some(Why::Vault);
        }
    }
    let sites: Vec<Site> = page.shown.iter().filter_map(|a| site(a)).collect();
    // Any page in view counts: two can sit side by side.
    if let Some(w) = sites.iter().find_map(|s| private_site(s, rules)) {
        return Some(w);
    }
    // Something still being typed in the address bar isn't where the page is.
    if let Some(w) = page
        .typing
        .as_deref()
        .and_then(site)
        .and_then(|s| private_site(&s, rules))
    {
        return Some(w);
    }
    sites.is_empty().then_some(Why::Unread)
}

fn private_site(s: &Site, rules: &Rules) -> Option<Why> {
    match s {
        Site::Host(h) => {
            if VAULT_SITES.iter().any(|v| under(h, v)) {
                Some(Why::Vault)
            } else if is_bank(h) {
                Some(Why::Bank)
            } else if rules.own.iter().any(|o| own_site(o, h)) {
                Some(Why::Yours)
            } else {
                None
            }
        }
        Site::Browser(page) => VAULT_PAGES
            .iter()
            .any(|v| page.starts_with(v))
            .then_some(Why::Vault),
    }
}

// --- Browsers --------------------------------------------------------------

/// Browsers by the name of their exe. Slack, VS Code and other apps built on
/// Chromium look the same to Windows, so nothing else tells them apart.
const BROWSERS: &[&str] = &[
    "chrome",
    "msedge",
    "firefox",
    "brave",
    "opera",
    "opera_gx",
    "vivaldi",
    "chromium",
    "arc",
    "zen",
    "librewolf",
    "waterfox",
    "floorp",
    "thorium",
    "duckduckgo",
    "tor",
    "iexplore",
    "comet",
    "helium",
    "yandex",
];

pub fn is_browser(app: &str) -> bool {
    let app = app.trim().to_lowercase();
    BROWSERS.contains(&app.as_str())
}

/// What browsers call themselves at the end of a window's title.
const BROWSER_NAMES: &[&str] = &[
    "google chrome",
    "microsoft edge",
    "microsoft\u{200b} edge",
    "mozilla firefox",
    "firefox",
    "brave",
    "opera",
    "vivaldi",
    "chromium",
    "librewolf",
    "waterfox",
];

/// Whether a browser's own part of the title says it's a private window. The
/// page's part doesn't count: a page about incognito mode is still a page.
fn private_browsing(title: &str) -> bool {
    let t = title.trim().to_lowercase();
    // Edge puts it before its name: "Page - [InPrivate] - Microsoft Edge".
    if t.contains("[inprivate]") {
        return true;
    }
    let Some(from) = BROWSER_NAMES.iter().filter_map(|b| t.rfind(b)).max() else {
        return false;
    };
    let tail = &t[from..];
    private_label(tail)
}

/// The words browsers use for a private window. Edge says InPrivate in every
/// language; most others keep the word incognito.
fn private_label(s: &str) -> bool {
    [
        "incognito",
        "inkognito",
        "inprivate",
        "private browsing",
        "(private)",
    ]
    .iter()
    .any(|w| s.contains(w))
}

/// Whether a toolbar button is the badge of a private window: the word alone,
/// perhaps with a count, as in "Incognito (2)". A bookmark says more.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_badge(button: &str) -> bool {
    let b = button.trim().to_lowercase();
    ["incognito", "inkognito", "inprivate"].iter().any(|w| {
        b.strip_prefix(w)
            .is_some_and(|rest| !rest.chars().any(char::is_alphabetic))
    })
}

// --- Addresses -------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Site {
    /// A web page's host, in lower case and without "www.".
    Host(String),
    /// One of the browser's own pages, a file or an empty tab: "settings/passwords".
    Browser(String),
}

/// What an address means, if it is one. Browsers leave out "https://" and
/// "www." in the address bar, so a bare host counts; words for a search don't.
pub fn site(address: &str) -> Option<Site> {
    let a = address.trim();
    let a = a.strip_prefix("view-source:").unwrap_or(a);
    if a.is_empty() || a.contains(char::is_whitespace) {
        return None;
    }
    let low = a.to_lowercase();
    let rest = match low.split_once("://") {
        Some(("http" | "https" | "ws" | "wss" | "ftp", rest)) => rest,
        // chrome://settings, edge://wallet, moz-extension://..., file:///C:/...
        Some((_, page)) => return Some(Site::Browser(page.to_string())),
        None => match low.split_once(':') {
            Some(("about", page)) => return Some(Site::Browser(page.to_string())),
            Some(("data" | "blob" | "javascript", _)) => return None,
            _ => &low,
        },
    };
    let host = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    // "name@host": what's before the @ is no part of the place.
    let host = host.rsplit('@').next().unwrap_or("");
    // An address in brackets is a computer by its number (IPv6).
    if host.starts_with('[') {
        return host.contains(']').then(|| Site::Host(host.to_string()));
    }
    let host = host.split(':').next().unwrap_or("").trim_end_matches('.');
    let fits = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '.' | '_'))
        && !host.split('.').any(str::is_empty)
        // One word on its own is a search, unless the address says http.
        && (host.contains('.') || host == "localhost" || low.contains("://"));
    fits.then(|| Site::Host(host.strip_prefix("www.").unwrap_or(host).to_string()))
}

/// `host` is `site` or a part of it: "online.example.com" of "example.com",
/// never "notexample.com".
fn under(host: &str, site: &str) -> bool {
    host.strip_suffix(site)
        .is_some_and(|head| head.is_empty() || head.ends_with('.'))
}

fn is_bank(host: &str) -> bool {
    // A company's pages for programmers hold no account.
    if ["docs.", "developer.", "developers."]
        .iter()
        .any(|d| host.starts_with(d))
    {
        return false;
    }
    // Only banks can register a name that ends in .bank.
    if host.ends_with(".bank") || BANKS.iter().any(|b| under(host, b)) {
        return true;
    }
    // The same bank under many countries' endings: "example.co.uk", "example.de".
    let parts: Vec<&str> = host.split('.').collect();
    let ending = match parts.as_slice() {
        [.., "co" | "com" | "net" | "org", last] if last.len() == 2 => 2,
        _ => 1,
    };
    parts.len() > ending && EVERYWHERE.contains(&parts[parts.len() - ending - 1])
}

// --- The user's own list ---------------------------------------------------

/// A name with only its letters and digits, in lower case: "KeePass XC" and
/// "keepassxc" are one app.
fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// An entry that is a web address, as its host.
fn own_host(entry: &str) -> Option<String> {
    match site(entry)? {
        // "localhost" and file names like "notes.txt" are entries by name too,
        // which own_names still checks.
        Site::Host(h) => Some(h),
        Site::Browser(_) => None,
    }
}

fn own_site(entry: &str, host: &str) -> bool {
    own_host(entry).is_some_and(|e| under(host, &e))
}

/// An entry that names the app, or stands in the title as whole words.
fn own_names(entry: &str, title: &str, app: &str) -> bool {
    let want = entry.trim().to_lowercase();
    if want.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
        return false;
    }
    if plain(&want) == plain(app) {
        return true;
    }
    let title = title.to_lowercase();
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    title.match_indices(&want).any(|(at, _)| {
        edge(title[..at].chars().next_back()) && edge(title[at + want.len()..].chars().next())
    })
}

/// What "Add this window" puts on the list: the site for a browser, the app
/// for anything else. Windows' own frame for Store apps has no name of its
/// own, so there it's the title.
pub fn entry_for(title: &str, app: &str, page: impl FnOnce() -> Page) -> Option<String> {
    if is_browser(app) {
        let page = page();
        return page.shown.iter().find_map(|a| match site(a) {
            Some(Site::Host(h)) => Some(h),
            _ => None,
        });
    }
    let name = if app.trim().is_empty() || is_frame(app) {
        title
    } else {
        app
    };
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The process that draws Store apps' windows for them.
fn is_frame(app: &str) -> bool {
    app.eq_ignore_ascii_case("applicationframehost")
}

// --- The built-in list -----------------------------------------------------

fn is_vault(title: &str, app: &str) -> bool {
    let known = |name: &str| {
        let n = plain(name);
        VAULTS.contains(&n.as_str()) || n.starts_with("keepass")
    };
    if is_frame(app) {
        return known(title.rsplit(" - ").next().unwrap_or(title));
    }
    known(app)
}

/// Password managers and authenticators, by exe name (see `plain`).
const VAULTS: &[&str] = &[
    "1password",
    "2fas",
    "2fasauth",
    "authenticator",
    "authy",
    "authydesktop",
    "bitwarden",
    "buttercup",
    "dashlane",
    "enpass",
    "enteauth",
    "icloudpasswords",
    "keeper",
    "keeperpasswordmanager",
    "lastpass",
    "microsoftauthenticator",
    "nordpass",
    "padloc",
    "passwordsafe",
    "protonauthenticator",
    "protonpass",
    "psono",
    "pwsafe",
    "roboform",
    "stickypassword",
    "stpass",
    "winauth",
    "yubicoauthenticator",
];

/// Password managers on the web: the vault, not the company's front page,
/// where the two have different names.
const VAULT_SITES: &[&str] = &[
    "1password.ca",
    "1password.com",
    "1password.eu",
    "app.dashlane.com",
    "app.nordpass.com",
    "keepersecurity.com",
    "keepersecurity.eu",
    "lastpass.com",
    "online.roboform.com",
    "pass.proton.me",
    "passwords.google.com",
    "vault.bitwarden.com",
    "vault.bitwarden.eu",
    "vault.zoho.com",
];

/// The browsers' own pages with saved passwords and cards.
const VAULT_PAGES: &[&str] = &[
    "logins",
    "password-manager",
    "settings/autofill",
    "settings/passwords",
    "settings/payments",
    "wallet",
];

/// Banks that keep one name under many countries' endings.
const EVERYWHERE: &[&str] = &[
    "abnamro",
    "barclays",
    "bbva",
    "bnpparibas",
    "citibank",
    "danskebank",
    "hsbc",
    "klarna",
    "n26",
    "nordea",
    "paypal",
    "rabobank",
    "raiffeisen",
    "revolut",
    "santander",
    "scotiabank",
    "standardbank",
    "swedbank",
    "unicredit",
];

/// Banks, cards and payment services, with everything under each name.
const BANKS: &[&str] = &[
    // South Africa
    "absa.africa",
    "absa.co.za",
    "africanbank.co.za",
    "albaraka.co.za",
    "bankzero.co.za",
    "bidvestbank.co.za",
    "capitecbank.co.za",
    "discovery.co.za",
    "fnb.co.za",
    "investec.co.za",
    "investec.com",
    "nedbank.co.za",
    "oldmutual.co.za",
    "ozow.com",
    "payfast.co.za",
    "payfast.io",
    "payflex.co.za",
    "paygate.co.za",
    "payjustnow.com",
    "peachpayments.com",
    "postbank.co.za",
    "rmb.co.za",
    "sasfin.com",
    "snapscan.co.za",
    "tymebank.co.za",
    "yoco.com",
    "zapper.com",
    // Elsewhere in Africa
    "accessbankplc.com",
    "ecobank.com",
    "equitybankgroup.com",
    "firstbanknigeria.com",
    "flutterwave.com",
    "fnbbotswana.co.bw",
    "fnbnamibia.com.na",
    "gtbank.com",
    "kcbgroup.com",
    "paystack.com",
    "ubagroup.com",
    "zenithbank.com",
    // North America
    "ally.com",
    "americanexpress.com",
    "bankofamerica.com",
    "bmo.com",
    "capitalone.com",
    "chase.com",
    "chime.com",
    "cibc.com",
    "citi.com",
    "citizensbank.com",
    "desjardins.com",
    "discover.com",
    "huntington.com",
    "mercury.com",
    "navyfederal.org",
    "pnc.com",
    "rbc.com",
    "rbcroyalbank.com",
    "regions.com",
    "royalbank.com",
    "schwab.com",
    "sofi.com",
    "tangerine.ca",
    "td.com",
    "tdbank.com",
    "truist.com",
    "usaa.com",
    "usbank.com",
    "wellsfargo.com",
    // United Kingdom and Ireland
    "aib.ie",
    "bankofireland.com",
    "bankofscotland.co.uk",
    "barclaycard.co.uk",
    "co-operativebank.co.uk",
    "firstdirect.com",
    "halifax-online.co.uk",
    "halifax.co.uk",
    "lloydsbank.co.uk",
    "lloydsbank.com",
    "metrobankonline.co.uk",
    "monzo.com",
    "nationwide.co.uk",
    "natwest.com",
    "nwolb.com",
    "rbs.co.uk",
    "starlingbank.com",
    "tsb.co.uk",
    "virginmoney.com",
    // Europe
    "belfius.be",
    "boursobank.com",
    "bunq.com",
    "caixabank.es",
    "comdirect.de",
    "commerzbank.de",
    "credit-agricole.fr",
    "deutsche-bank.de",
    "dkb.de",
    "dnb.no",
    "handelsbanken.se",
    "ideal.nl",
    "ing.be",
    "ing.com",
    "ing.de",
    "ing.nl",
    "intesasanpaolo.com",
    "kbc.be",
    "labanquepostale.fr",
    "mbank.pl",
    "pkobp.pl",
    "postbank.de",
    "postfinance.ch",
    "seb.se",
    "societegenerale.fr",
    "sparkasse.de",
    "twint.ch",
    "ubs.com",
    // Asia, Australia and New Zealand
    "anz.co.nz",
    "anz.com",
    "anz.com.au",
    "asb.co.nz",
    "axisbank.com",
    "bankwest.com.au",
    "bnz.co.nz",
    "commbank.com.au",
    "dbs.com",
    "dbs.com.sg",
    "emiratesnbd.com",
    "hdfcbank.com",
    "icicibank.com",
    "kiwibank.co.nz",
    "kotak.com",
    "nab.com.au",
    "ocbc.com",
    "onlinesbi.sbi",
    "paytm.com",
    "razorpay.com",
    "sbi.co.in",
    "uob.com.sg",
    "westpac.co.nz",
    "westpac.com.au",
    // Latin America
    "bradesco.com.br",
    "itau.com.br",
    "mercadopago.com",
    "mercadopago.com.ar",
    "mercadopago.com.br",
    "nubank.com.br",
    // Payment services
    "affirm.com",
    "afterpay.com",
    "billing.stripe.com",
    "buy.stripe.com",
    "cash.app",
    "checkout.stripe.com",
    "clearpay.co.uk",
    "connect.stripe.com",
    "dashboard.stripe.com",
    "gocardless.com",
    "invoice.stripe.com",
    "neteller.com",
    "pay.google.com",
    "payments.google.com",
    "payoneer.com",
    "remitly.com",
    "sendwave.com",
    "skrill.com",
    "transferwise.com",
    "venmo.com",
    "wallet.google.com",
    "westernunion.com",
    "wise.com",
    "zellepay.com",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn at(address: &str) -> Page {
        Page {
            shown: vec![address.into()],
            ..Default::default()
        }
    }

    /// A Chrome window on one address, with nothing added by the user.
    fn chrome(address: &str) -> Option<Why> {
        judge(
            "A page - Google Chrome",
            "chrome",
            &Rules::default(),
            || at(address),
        )
    }

    fn own(list: &[&str]) -> Rules {
        Rules {
            on: true,
            own: list.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn never() -> Page {
        panic!("asked for the address of a window that isn't a browser's")
    }

    #[test]
    fn banks_are_private_in_the_way_browsers_write_them() {
        for a in [
            "https://www.fnb.co.za/",
            "fnb.co.za",
            "online.fnb.co.za/login?next=/#top",
            "https://secure.chase.com:443/web",
            "https://user@www.paypal.com/signin",
            "https://example.com@paypal.com/",
            "paypal.co.uk",
            "https://www.hsbc.com.hk/",
            "HTTPS://WWW.HSBC.CO.UK/",
            "https://anything.bank/",
            "https://checkout.stripe.com/c/pay/x",
            "view-source:https://monzo.com",
        ] {
            assert_eq!(chrome(a), Some(Why::Bank), "{a}");
        }
    }

    #[test]
    fn other_sites_are_not() {
        for a in [
            "https://github.com/",
            "https://notfnb.co.za/",
            "https://fnb.co.za.example.com/",
            "https://example.com/?to=paypal.com",
            "https://example.com/paypal.com",
            "https://paypal.com@example.com/",
            "https://docs.stripe.com/api",
            "https://developer.paypal.com/home",
            "https://stripe.com/",
            "https://hsbc.example.com/",
            "http://localhost:5173/",
            "http://192.168.0.4:8188/",
            "http://[::1]:3000/",
            "chrome://newtab/",
            "about:blank",
            "file:///C:/notes/bank.html",
        ] {
            assert_eq!(chrome(a), None, "{a}");
        }
    }

    #[test]
    fn an_address_that_cant_be_read_keeps_the_window_private_and_says_so() {
        for a in [
            "",
            "how to bake bread",
            "bread",
            "data:text/html,hi",
            "a..b",
        ] {
            assert_eq!(chrome(a), Some(Why::Unread), "{a}");
        }
        let none = judge(
            "A page - Google Chrome",
            "chrome",
            &Rules::default(),
            Page::default,
        );
        assert_eq!(none, Some(Why::Unread));
        assert!(Why::Unread.note().contains("couldn't be read"));
    }

    #[test]
    fn typing_in_the_address_bar_never_lets_a_page_through() {
        let page = |shown: &[&str], typing: &str| Page {
            shown: shown.iter().map(|s| s.to_string()).collect(),
            typing: Some(typing.into()),
            ..Default::default()
        };
        let see = |p: Page| judge("Tab - Google Chrome", "chrome", &Rules::default(), || p);
        // The page itself can't be read: what's typed says nothing about it.
        assert_eq!(see(page(&[], "github.com")), Some(Why::Unread));
        assert_eq!(
            see(page(&["https://www.absa.co.za/"], "git")),
            Some(Why::Bank)
        );
        assert_eq!(
            see(page(&["https://github.com/"], "absa.co.za")),
            Some(Why::Bank)
        );
        assert_eq!(see(page(&["https://github.com/"], "how to")), None);
    }

    #[test]
    fn one_private_page_beside_another_is_enough() {
        let two = || Page {
            shown: vec![
                "https://github.com/".into(),
                "https://www.nedbank.co.za/".into(),
            ],
            ..Default::default()
        };
        assert_eq!(
            judge("x", "msedge", &Rules::default(), two),
            Some(Why::Bank)
        );
    }

    #[test]
    fn password_managers_are_private_by_app_site_and_browser_page() {
        for app in [
            "1Password",
            "Bitwarden",
            "KeePass",
            "KeePassXC",
            "Authy Desktop",
            "NordPass",
        ] {
            assert_eq!(
                judge("Vault", app, &Rules::default(), never),
                Some(Why::Vault),
                "{app}"
            );
        }
        let store = |title| judge(title, "ApplicationFrameHost", &Rules::default(), never);
        assert_eq!(store("Bitwarden"), Some(Why::Vault));
        assert_eq!(store("Calculator"), None);
        for a in [
            "https://vault.bitwarden.com/#/vault",
            "https://my.1password.com/",
            "chrome://password-manager/passwords",
            "edge://wallet/passwords",
            "edge://settings/passwords",
            "about:logins",
        ] {
            assert_eq!(chrome(a), Some(Why::Vault), "{a}");
        }
        let tab = |t| {
            judge(t, "chrome", &Rules::default(), || {
                at("chrome-extension://abcdef/index.html")
            })
        };
        assert_eq!(
            tab("Bitwarden Password Manager - Google Chrome"),
            Some(Why::Vault)
        );
        assert_eq!(tab("JSON viewer - Google Chrome"), None);
        assert_eq!(chrome("https://bitwarden.com/help/"), None);
        assert_eq!(chrome("chrome://settings/appearance"), None);
    }

    #[test]
    fn private_browsing_shows_in_the_browsers_part_of_the_title_only() {
        for (title, app) in [
            ("New Incognito tab - Google Chrome (Incognito)", "chrome"),
            ("News - [InPrivate] - Microsoft\u{200b} Edge", "msedge"),
            ("News \u{2014} Mozilla Firefox Private Browsing", "firefox"),
            ("News - Brave (Private)", "brave"),
        ] {
            assert_eq!(
                judge(title, app, &Rules::default(), never),
                Some(Why::Browsing),
                "{title}"
            );
        }
        let news = || at("https://news.example.com/");
        for title in [
            "How incognito mode works - Google Chrome",
            "Private browsing explained \u{2014} Mozilla Firefox",
            "Firefox private browsing vs Chrome incognito - Google Chrome",
        ] {
            assert_eq!(
                judge(title, "chrome", &Rules::default(), news),
                None,
                "{title}"
            );
        }
        // Chrome's title has no word for it, but its window's own name does.
        let badge = || Page {
            name: Some("News - Google Chrome (Incognito)".into()),
            ..at("https://news.example.com/")
        };
        let v = judge("News - Google Chrome", "chrome", &Rules::default(), badge);
        assert_eq!(v, Some(Why::Browsing));
        assert!(is_badge("Incognito") && is_badge("Incognito (2)") && is_badge("InPrivate"));
        assert!(!is_badge("Incognito tips") && !is_badge("Reload"));
    }

    #[test]
    fn the_users_own_list_takes_apps_sites_and_titles() {
        let r = own(&["WhatsApp", "mail.google.com", "Payslip"]);
        assert_eq!(judge("Chats", "WhatsApp", &r, never), Some(Why::Yours));
        assert_eq!(
            judge("Payslip May.pdf - Reader", "reader", &r, never),
            Some(Why::Yours)
        );
        assert_eq!(judge("Payslips", "reader", &r, never), None);
        let on = |a: &'static str| judge("Inbox - Google Chrome", "chrome", &r, move || at(a));
        assert_eq!(on("https://mail.google.com/mail/u/0"), Some(Why::Yours));
        assert_eq!(on("https://docs.google.com/"), None);
        // Written with the whole address, or too short to mean anything.
        assert!(own_site("https://www.example.com/login", "app.example.com"));
        assert_eq!(judge("a b c", "x", &own(&["", " ", "a"]), never), None);
        // A letter outside the alphabet doesn't cut a title in half.
        assert_eq!(judge("\u{e9}payslip", "reader", &r, never), None);
    }

    #[test]
    fn chats_and_mail_stay_visible_until_added() {
        assert_eq!(judge("Chats", "WhatsApp", &Rules::default(), never), None);
        assert_eq!(
            judge("general - Slack", "slack", &Rules::default(), never),
            None
        );
        assert_eq!(chrome("https://mail.google.com/"), None);
    }

    #[test]
    fn switched_off_nothing_is_private() {
        let off = Rules {
            on: false,
            ..own(&["WhatsApp"])
        };
        assert_eq!(judge("Vault", "1Password", &off, never), None);
        assert_eq!(judge("x", "chrome", &off, never), None);
    }

    #[test]
    fn adding_a_window_takes_its_site_or_its_app() {
        let add = |t, app, a: &'static str| entry_for(t, app, move || at(a));
        assert_eq!(
            add(
                "Inbox - Google Chrome",
                "chrome",
                "https://www.example.com/a"
            )
            .as_deref(),
            Some("example.com")
        );
        assert_eq!(add("New tab", "chrome", "chrome://newtab/"), None);
        assert_eq!(
            entry_for("Chats", "WhatsApp", never).as_deref(),
            Some("WhatsApp")
        );
        assert_eq!(
            entry_for("Mail", "ApplicationFrameHost", never).as_deref(),
            Some("Mail")
        );
    }

    #[test]
    fn a_note_never_names_the_window_and_is_known_again() {
        for w in [
            Why::Vault,
            Why::Bank,
            Why::Browsing,
            Why::Yours,
            Why::Unread,
        ] {
            let n = w.note();
            assert!(
                n.starts_with(NOTE) && is_note(&format!("Not done: {n}")),
                "{n}"
            );
        }
        assert!(!is_note("That window has closed."));
    }

    #[test]
    fn the_lists_are_written_the_way_they_are_compared() {
        for l in [BANKS, VAULT_SITES] {
            for s in l {
                assert_eq!(site(s), Some(Site::Host(s.to_string())), "{s}");
            }
        }
        for v in VAULTS {
            assert_eq!(&plain(v), v);
        }
    }
}
