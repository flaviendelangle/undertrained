import * as React from "react";

import { ActivityIcon, LogInIcon } from "lucide-react";
import { signIn, useSession } from "next-auth/react";
import Image from "next/image";
import Link from "next/link";
import { useRouter } from "next/navigation";

import { PageToolbar } from "~/components/layouts/PageToolbar";
import { TOOLS, createToolLabels } from "~/components/toolbox/tools";
import { useT } from "~/i18n/useT";

import stravaButton from "../../public/strava-connect-button-orange.svg";
import { SharedLayout } from "../components/layouts/SharedLayout";
import { NextPageWithLayout } from "./_app";

const LoginPage: NextPageWithLayout = () => {
  const t = useT();
  const toolLabels = createToolLabels(t);
  const router = useRouter();
  const session = useSession();
  const callbackUrl =
    typeof window === "undefined"
      ? "/journal"
      : (() => {
          const requested = new URLSearchParams(window.location.search).get(
            "callbackUrl",
          );
          return requested?.startsWith("/api/desktop/authorize?")
            ? requested
            : "/journal";
        })();

  if (session.data?.user) {
    router.replace(callbackUrl);
  }

  if (session.status === "loading") {
    return null;
  }

  return (
    <main className="flex h-dvh flex-col overflow-hidden">
      <PageToolbar title={t("nav.login")} icon={LogInIcon} />
      <div className="from-background via-background to-primary/10 relative flex min-h-0 flex-1 overflow-y-auto bg-linear-to-br px-4 py-6 sm:py-8">
        <div
          aria-hidden
          className="pointer-events-none absolute inset-0 overflow-hidden"
        >
          <ActivityIcon className="text-primary/3 absolute -right-20 -bottom-20 size-112 rotate-12" />
        </div>

        <div className="relative m-auto flex w-full max-w-md flex-col items-center gap-6 sm:gap-10">
          <div className="flex flex-col items-center gap-2 text-center sm:gap-3">
            <div className="flex items-center gap-2 text-[clamp(2rem,10vw,3rem)] leading-none sm:gap-3">
              <ActivityIcon className="text-primary size-[0.85em]" />
              <h2 className="text-foreground font-black tracking-tight">
                Undertrained
              </h2>
            </div>
            <p className="text-muted-foreground text-balance sm:text-lg">
              {t("auth.tagline")}
            </p>
          </div>

          <button
            className="transition-transform hover:scale-105 active:scale-100"
            onClick={() => signIn("strava", { callbackUrl })}
          >
            <Image
              priority
              src={stravaButton}
              alt={t("auth.loginWithStrava")}
            />
          </button>

          <nav
            aria-label={t("auth.toolbox")}
            className="border-border bg-card/50 w-full rounded-lg border p-3 sm:p-4"
          >
            <div className="border-border mb-1 flex flex-wrap items-center justify-between gap-2 border-b pb-3">
              <h2 className="text-foreground text-sm font-semibold">
                {t("auth.toolbox")}
              </h2>
              <span className="text-muted-foreground bg-muted rounded-full px-2.5 py-0.5 text-xs">
                {t("auth.noLoginRequired")}
              </span>
            </div>
            <div className="-mx-1 -mb-1 grid grid-cols-2 gap-x-4">
              {TOOLS.map(({ id, icon: Icon }) => (
                <Link
                  key={id}
                  href={`/toolbox/${id}`}
                  className="text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-ring flex min-h-11 items-center gap-2 rounded-md p-1 text-sm leading-tight text-balance focus-visible:ring-2"
                >
                  <Icon className="text-primary size-4 shrink-0" />
                  {toolLabels[id]}
                </Link>
              ))}
            </div>
          </nav>

          <Link
            href="/privacy"
            className="text-muted-foreground hover:text-foreground text-xs underline underline-offset-3"
          >
            {t("auth.privacyPolicy")}
          </Link>
        </div>
      </div>
    </main>
  );
};

LoginPage.getLayout = function getLayout(page) {
  return <SharedLayout>{page}</SharedLayout>;
};

export default LoginPage;
