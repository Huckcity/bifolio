import type { ReactNode } from "react";
import type { AppRoute, NavigateOptions } from "../lib/router";
import { routePath } from "../lib/router";

interface LayoutProps {
  route: AppRoute;
  onNavigate: (route: AppRoute, options?: NavigateOptions) => void;
  onOpenResendModal: () => void;
  children: ReactNode;
}

const NAV_ITEMS: Array<{ route: AppRoute; label: string; hash?: string }> = [
  { route: "/", label: "Overview" },
  { route: "/studio", label: "Browser editor" },
  { route: "/tms", label: "For teams" },
  { route: "/compare", label: "Compare" },
  { route: "/", label: "Pricing", hash: "pricing" },
  { route: "/docs", label: "For developers" },
];

export function Layout({ route, onNavigate, onOpenResendModal, children }: LayoutProps) {
  const handleLink =
    (target: AppRoute, options?: NavigateOptions) => (e: React.MouseEvent<HTMLAnchorElement>) => {
      e.preventDefault();
      onNavigate(target, options);
    };

  return (
    <div className="app-shell">
      <header className="masthead">
        <div className="container masthead-inner">
          <a href="/" className="brand-mark" onClick={handleLink("/")}>
            <span className="brand-folio-glyph" aria-hidden="true" />
            <span className="brand-title">Bifolio</span>
            <span className="brand-edition">App translation</span>
          </a>

          <nav className="nav-links" aria-label="Primary navigation">
            {NAV_ITEMS.map((item) => {
              const href = item.hash ? `/#${item.hash}` : routePath(item.route);
              const isActive = !item.hash && route === item.route;
              return (
                <a
                  key={href}
                  href={href}
                  className={`nav-link${isActive ? " active" : ""}`}
                  aria-current={isActive ? "page" : undefined}
                  onClick={handleLink(item.route, item.hash ? { hash: item.hash } : undefined)}
                >
                  {item.label}
                </a>
              );
            })}
          </nav>

          <div className="nav-actions">
            <a href="/studio/" className="btn btn-primary btn-sm" onClick={handleLink("/studio")}>
              Open a file free
            </a>
          </div>
        </div>
      </header>

      <main>{children}</main>

      <footer className="site-footer">
        <div className="container footer-inner">
          <div className="footer-note">
            Bifolio, translation software for apps and websites. Support:{" "}
            <a href="mailto:support@bifolio.io">support@bifolio.io</a>.
          </div>

          <div className="footer-links">
            <a href="/tms/" onClick={handleLink("/tms")}>
              For teams
            </a>
            <a href="/xliff-editor/" onClick={handleLink("/xliff-editor")}>
              XLIFF Editor
            </a>
            <a href="/vs-trados/" onClick={handleLink("/vs-trados")}>
              vs Trados
            </a>
            <a href="/vs-lokalise-crowdin/" onClick={handleLink("/vs-lokalise-crowdin")}>
              vs Lokalise &amp; Crowdin
            </a>
            <a href="/icu-plural-checker/" onClick={handleLink("/icu-plural-checker")}>
              ICU Plural Checker
            </a>
            <a href="/docs/" onClick={handleLink("/docs")}>
              For developers
            </a>
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={onOpenResendModal}
            >
              Resend Licence Key
            </button>
            <a href="https://partners.algd.store/?p=bifolio" data-testid="footer-partners-link">
              Partners
            </a>
            <a href="/legal/terms/" onClick={handleLink("/legal/terms")}>
              Terms
            </a>
            <a href="/legal/privacy/" onClick={handleLink("/legal/privacy")}>
              Privacy
            </a>
            <a href="/legal/refunds/" onClick={handleLink("/legal/refunds")}>
              Refunds
            </a>
          </div>
        </div>
      </footer>
    </div>
  );
}
