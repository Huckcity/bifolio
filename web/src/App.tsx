import { useState } from "react";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { Layout } from "./components/Layout";
import { ResendLicenceModal } from "./components/PricingSection";
import { useRoute } from "./lib/router";
import { ComparePage } from "./pages/ComparePage";
import { DocsPage } from "./pages/DocsPage";
import { LandingPage } from "./pages/LandingPage";
import { LegalPage } from "./pages/LegalPage";
import {
  IcuPluralCheckerPage,
  VsLokaliseCrowdinPage,
  VsTradosPage,
  XliffEditorPage,
} from "./pages/SeoLandingPages";
import { StudioPage } from "./pages/StudioPage";
import { SuccessPage } from "./pages/SuccessPage";
import { TmsPage } from "./pages/TmsPage";

export function App() {
  const [route, navigate] = useRoute();
  const [resendOpen, setResendOpen] = useState(false);

  return (
    <ErrorBoundary scope="Application">
      <Layout
        route={route}
        onNavigate={navigate}
        onOpenResendModal={() => setResendOpen(true)}
      >
        {route === "/" && (
          <LandingPage onNavigate={navigate} onOpenResendModal={() => setResendOpen(true)} />
        )}
        {route === "/studio" && (
          <ErrorBoundary scope="Browser Studio">
            <StudioPage onNavigate={navigate} />
          </ErrorBoundary>
        )}
        {route === "/tms" && (
          <ErrorBoundary scope="Team TMS">
            <TmsPage onNavigate={navigate} />
          </ErrorBoundary>
        )}
        {route === "/compare" && <ComparePage onNavigate={navigate} />}
        {route === "/docs" && <DocsPage onNavigate={navigate} />}
        {route === "/xliff-editor" && <XliffEditorPage onNavigate={navigate} />}
        {route === "/vs-trados" && <VsTradosPage onNavigate={navigate} />}
        {route === "/vs-lokalise-crowdin" && <VsLokaliseCrowdinPage onNavigate={navigate} />}
        {route === "/icu-plural-checker" && <IcuPluralCheckerPage onNavigate={navigate} />}
        {route === "/legal/terms" && <LegalPage kind="terms" onNavigate={navigate} />}
        {route === "/legal/privacy" && <LegalPage kind="privacy" onNavigate={navigate} />}
        {route === "/legal/refunds" && <LegalPage kind="refunds" onNavigate={navigate} />}
        {route === "/success" && <SuccessPage onNavigate={navigate} />}

        <ResendLicenceModal open={resendOpen} onClose={() => setResendOpen(false)} />
      </Layout>
    </ErrorBoundary>
  );
}
