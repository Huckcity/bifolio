import { useEffect, useState } from "react";
import routeMeta from "./route-meta.json";

export type AppRoute =
  | "/"
  | "/studio"
  | "/tms"
  | "/compare"
  | "/docs"
  | "/xliff-editor"
  | "/vs-trados"
  | "/vs-lokalise-crowdin"
  | "/icu-plural-checker"
  | "/legal/terms"
  | "/legal/privacy"
  | "/legal/refunds"
  | "/success";

const KNOWN_ROUTES: AppRoute[] = [
  "/",
  "/studio",
  "/tms",
  "/compare",
  "/docs",
  "/xliff-editor",
  "/vs-trados",
  "/vs-lokalise-crowdin",
  "/icu-plural-checker",
  "/legal/terms",
  "/legal/privacy",
  "/legal/refunds",
  "/success",
];

/**
 * Public URL path for a route. GitHub Pages serves each prerendered route from
 * `<route>/index.html` and 301s the no-slash form, so every link, canonical and
 * sitemap entry uses the trailing-slash path.
 */
export function routePath(route: AppRoute): string {
  return route === "/" ? "/" : `${route}/`;
}

export function routeUrl(route: AppRoute): string {
  return `https://bifolio.io${routePath(route)}`;
}

function normalizePath(raw: string): AppRoute {
  const clean = raw.split("?")[0].split("#")[0].replace(/\/+$/, "") || "/";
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

export interface NavigateOptions {
  hash?: string;
  query?: Record<string, string>;
}

export function navigateTo(route: AppRoute, options?: NavigateOptions): void {
  if (typeof window === "undefined") return;
  const qs =
    options?.query && Object.keys(options.query).length > 0
      ? `?${new URLSearchParams(options.query).toString()}`
      : "";
  const fragment = options?.hash ? `#${options.hash.replace(/^#/, "")}` : "";
  const useHash = window.location.protocol === "file:" || window.location.hash.startsWith("#/");

  if (useHash) {
    window.location.hash = `#${route}${qs}`;
  } else {
    window.history.pushState({}, "", `${routePath(route)}${qs}${fragment}`);
    window.dispatchEvent(new PopStateEvent("popstate"));
  }

  if (options?.hash) {
    const targetId = options.hash.replace(/^#/, "");
    requestAnimationFrame(() => {
      const el = document.getElementById(targetId);
      if (el) {
        el.scrollIntoView({ behavior: "smooth", block: "start" });
      }
    });
  } else {
    window.scrollTo({ top: 0, behavior: "auto" });
  }
}

export function syncDocumentMeta(route: AppRoute): void {
  if (typeof document === "undefined") return;
  const meta = routeMeta[route] || routeMeta["/"];
  document.title = meta.title;

  const setMeta = (selector: string, attr: string, value: string) => {
    const el = document.querySelector(selector);
    if (el) el.setAttribute(attr, value);
  };

  setMeta('meta[name="description"]', "content", meta.description);
  setMeta('meta[property="og:title"]', "content", meta.ogTitle);
  setMeta('meta[property="og:description"]', "content", meta.ogDescription);
  setMeta('meta[property="og:url"]', "content", routeUrl(route));
  setMeta('meta[name="twitter:title"]', "content", meta.ogTitle);
  setMeta('meta[name="twitter:description"]', "content", meta.ogDescription);
  setMeta('link[rel="canonical"]', "href", routeUrl(route));
}

export function useRoute(): [AppRoute, (route: AppRoute, options?: NavigateOptions) => void] {
  const [route, setRoute] = useState<AppRoute>(() => readCurrentRoute());

  useEffect(() => {
    syncDocumentMeta(route);
  }, [route]);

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
