import { useState } from "react";
import { Layout } from "./components/Layout";
import { ResendLicenceModal } from "./components/PricingSection";
import { useRoute } from "./lib/router";
import { ComparePage } from "./pages/ComparePage";
import { DocsPage } from "./pages/DocsPage";
import { LandingPage } from "./pages/LandingPage";
import { LegalPage } from "./pages/LegalPage";
import { StudioPage } from "./pages/StudioPage";
import { SuccessPage } from "./pages/SuccessPage";

export function App() {
  const [route, navigate] = useRoute();
  const [resendOpen, setResendOpen] = useState(false);

  return (
    <Layout
      route={route}
      onNavigate={navigate}
      onOpenResendModal={() => setResendOpen(true)}
    >
      {route === "/" && (
        <LandingPage onNavigate={navigate} onOpenResendModal={() => setResendOpen(true)} />
      )}
      {route === "/studio" && <StudioPage />}
      {route === "/compare" && <ComparePage onNavigate={navigate} />}
      {route === "/docs" && <DocsPage onNavigate={navigate} />}
      {route === "/legal/terms" && <LegalPage kind="terms" onNavigate={navigate} />}
      {route === "/legal/privacy" && <LegalPage kind="privacy" onNavigate={navigate} />}
      {route === "/legal/refunds" && <LegalPage kind="refunds" onNavigate={navigate} />}
      {route === "/success" && <SuccessPage onNavigate={navigate} />}

      <ResendLicenceModal open={resendOpen} onClose={() => setResendOpen(false)} />
    </Layout>
  );
}
