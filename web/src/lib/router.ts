import { useEffect, useState } from "react";

export type AppRoute =
  | "/"
  | "/studio"
  | "/compare"
  | "/docs"
  | "/legal/terms"
  | "/legal/privacy"
  | "/legal/refunds"
  | "/success";

const KNOWN_ROUTES: AppRoute[] = [
  "/",
  "/studio",
  "/compare",
  "/docs",
  "/legal/terms",
  "/legal/privacy",
  "/legal/refunds",
  "/success",
];

function normalizePath(raw: string): AppRoute {
  const clean = raw.split("?")[0].replace(/\/+$/, "") || "/";
  if (KNOWN_ROUTES.includes(clean as AppRoute)) {
    return clean as AppRoute;
  }
  return "/";
}

export function readCurrentRoute(): AppRoute {
  if (typeof window === "undefined") return "/";
  const hash = window.location.hash;
  if (hash.startsWith("#/")) {
    return normalizePath(hash.slice(1));
  }
  return normalizePath(window.location.pathname);
}

export function readQueryParam(name: string): string | null {
  if (typeof window === "undefined") return null;
  const searchParams = new URLSearchParams(window.location.search);
  const direct = searchParams.get(name);
  if (direct) return direct;
  const hash = window.location.hash;
  const qIndex = hash.indexOf("?");
  if (qIndex >= 0) {
    return new URLSearchParams(hash.slice(qIndex + 1)).get(name);
  }
  return null;
}

export function navigateTo(route: AppRoute): void {
  if (typeof window === "undefined") return;
  const useHash = window.location.protocol === "file:" || window.location.hash.startsWith("#/");
  if (useHash) {
    window.location.hash = `#${route}`;
  } else {
    window.history.pushState({}, "", route);
    window.dispatchEvent(new PopStateEvent("popstate"));
  }
  window.scrollTo({ top: 0, behavior: "auto" });
}

export function useRoute(): [AppRoute, (route: AppRoute) => void] {
  const [route, setRoute] = useState<AppRoute>(() => readCurrentRoute());

  useEffect(() => {
    const sync = () => setRoute(readCurrentRoute());
    window.addEventListener("popstate", sync);
    window.addEventListener("hashchange", sync);
    return () => {
      window.removeEventListener("popstate", sync);
      window.removeEventListener("hashchange", sync);
    };
  }, []);

  return [route, navigateTo];
}
