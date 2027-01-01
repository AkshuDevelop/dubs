import * as React from "react";
import { Check } from "lucide-react";
import { CaptionPreset } from "@/types";
import { cn } from "@/lib/utils";
import { CAPTION_PREVIEW_DIR, previewSrc } from "@/lib/caption-previews";
import { PresetLivePreview } from "@/components/shared/preset-preview-grid";
import type { AspectRatioClass } from "@/lib/project-aspect";

/**
 * Directory (under the app local data dir) holding one thumbnail per animated
 * preset. Previews are captured when a preset is saved and named after the
 * preset id, so deleting a preset can delete its image by convention.
 */
export { CAPTION_PREVIEW_DIR };

/**
 * Preview thumbnail for an animated caption preset. Renders a live
 * GPU-composited sample-text preview immediately, and upgrades to the rendered
 * Resolve PNG when one has been captured.
 */
export function PresetThumbnail({
  preset,
  selected,
  aspectKind = "landscape_16_9",
  className,
}: {
  preset: CaptionPreset;
  selected?: boolean;
  aspectKind?: AspectRatioClass;
  className?: string;
}) {
  const [src, setSrc] = React.useState<string | null>(null);
  const [failed, setFailed] = React.useState(false);

  React.useEffect(() => {
    let cancelled = false;
    setFailed(false);
    setSrc(null);
    if (!preset.previewImage) return;

    previewSrc(
      preset.previewImage,
      preset.previewUpdatedAt ?? preset.updatedAt,
    )
      .then((path) => {
        if (!cancelled) setSrc(path);
      })
      .catch(() => {
        if (!cancelled) setFailed(true);
      });

    return () => {
      cancelled = true;
    };
  }, [preset.previewImage, preset.previewUpdatedAt, preset.updatedAt]);

  const showImage = Boolean(src) && !failed;

  return (
    <div
      className={cn(
        // Previews render with a dark neutral background so light-filled text
        // stays legible in both themes even without footage behind it.
        "relative flex h-9 w-16 shrink-0 items-center justify-center overflow-hidden rounded border bg-zinc-950",
        selected ? "border-primary" : "border-border",
        className,
      )}
    >
      {showImage ? (
        <img
          src={src!}
          alt=""
          // `absolute inset-0` rather than `size-full`: the container sizes
          // itself from `aspect-video`, which leaves its height indefinite, so
          // a percentage height on the image falls back to the image's
          // intrinsic height and overflows the (centred, clipped) box.
          className="absolute inset-0 size-full object-cover"
          onError={() => setFailed(true)}
        />
      ) : (
        <PresetLivePreview
          preset={preset}
          aspectKind={aspectKind}
          size="card"
          className="absolute inset-0 h-full min-h-0 w-full pt-5"
        />
      )}

      {selected && (
        <span className="absolute bottom-2 right-2 flex size-4 items-center justify-center rounded-full bg-primary text-primary-foreground shadow-sm">
          <Check className="size-2.5" />
        </span>
      )}
    </div>
  );
}
