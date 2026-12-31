import { CircleHelp, Heart, Moon, Settings as SettingsIcon, Sun } from "lucide-react";
import { useTranslation } from "react-i18next";
import { IconButton } from "@/components/kit";
import { HelpDialog } from "@/components/dialogs/help-dialog";
import { SettingsDialog } from "@/components/dialogs/settings-dialog";
import { SupportDialog } from "@/components/dialogs/support-dialog";
import { useTheme } from "@/components/shared/theme-provider";

export function SettingsActions() {
  const { t } = useTranslation();
  const { resolvedTheme, setTheme } = useTheme();
  const isDark = resolvedTheme === "dark";

  return (
    <>
      <IconButton
        label={isDark ? t("settings.theme.light", "Light mode") : t("settings.theme.dark", "Dark mode")}
        onClick={() => setTheme(isDark ? "light" : "dark")}
      >
        {isDark ? <Sun className="size-4" aria-hidden="true" /> : <Moon className="size-4" aria-hidden="true" />}
      </IconButton>
      <SupportDialog trigger={
        <IconButton label={t("settings.support.supportAutoSubs")}>
          <Heart className="size-4" aria-hidden="true" />
        </IconButton>
      } />
      <HelpDialog trigger={
        <IconButton label={t("settings.help")}>
          <CircleHelp className="size-4" aria-hidden="true" />
        </IconButton>
      } />
      <SettingsDialog
        trigger={
          <IconButton label={t("settings.title")}>
            <SettingsIcon className="size-4" aria-hidden="true" />
          </IconButton>
        }
      />
    </>
  );
}
