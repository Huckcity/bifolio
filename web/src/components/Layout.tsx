import type { ReactNode } from "react";
import type { AppRoute } from "../lib/router";

interface LayoutProps {
  route: AppRoute;
  onNavigate: (route: AppRoute) => void;
  onOpenResendModal: () => void;
  children: ReactNode;
}

const NAV_ITEMS: Array<{ route: AppRoute; label: string }> = [
  { route: "/", label: "Overview" },
  { route: "/studio", label: "Studio" },
  { route: "/compare", label: "Comparison" },
  { route: "/docs", label: "Docs" },
];

export function Layout({ route, onNavigate, onOpenResendModal, children }: LayoutProps) {
  const handleLink = (target: AppRoute) => (e: React.MouseEvent<HTMLAnchorElement>) => {
    e.preventDefault();
    onNavigate(target);
  };

  return (
    <div className="app-shell">
      <header className="masthead">
        <div className="container masthead-inner">
          <a href="/" className="brand-mark" onClick={handleLink("/")}>
            <span className="brand-folio-glyph" aria-hidden="true" />
            <span className="brand-title">Bifolio</span>
            <span className="brand-edition">CAT · ICU · LQA</span>
          </a>

          <nav className="nav-links" aria-label="Primary navigation">
            {NAV_ITEMS.map((item) => (
              <a
                key={item.route}
                href={item.route}
                className={`nav-link${route === item.route ? " active" : ""}`}
                aria-current={route === item.route ? "page" : undefined}
                onClick={handleLink(item.route)}
              >
                {item.label}
              </a>
            ))}
          </nav>

          <div className="nav-actions">
            <a href="/studio" className="btn btn-primary btn-sm" onClick={handleLink("/studio")}>
              Open Studio
            </a>
          </div>
        </div>
      </header>

      <main>{children}</main>

      <footer className="site-footer">
        <div className="container footer-inner">
          <div className="footer-note">
            Bifolio — Localization engineering, translation memory, and automated LQA. Contact{" "}
            <a href="mailto:support@bifolio.io">support@bifolio.io</a>.
          </div>

          <div className="footer-links">
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={onOpenResendModal}
            >
              Resend Licence Key
            </button>
            <a href="/docs" onClick={handleLink("/docs")}>
              Docs
            </a>
            <a href="/legal/terms" onClick={handleLink("/legal/terms")}>
              Terms
            </a>
            <a href="/legal/privacy" onClick={handleLink("/legal/privacy")}>
              Privacy
            </a>
            <a href="/legal/refunds" onClick={handleLink("/legal/refunds")}>
              Refunds
            </a>
          </div>
        </div>
      </footer>
    </div>
  );
}
