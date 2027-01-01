import { useEffect, useState } from "react";
import { FileSymbol } from "../../components/icons";
import { desktop } from "../../services/desktop";

const IMAGE = /\.(jpe?g|png|gif|webp|bmp|heic|heif)$/i;

/** A small preview when there is one, and otherwise an icon for the type. */
export function Thumbnail({
  id,
  name,
  available,
}: {
  id: string;
  name: string;
  available: boolean;
}) {
  const [image, setImage] = useState<string | null>(null);
  const wanted = available && IMAGE.test(name);
  useEffect(() => {
    if (!wanted) return;
    let current = true;
    desktop.thumbnail(id).then(
      (data) => current && setImage(data),
      () => undefined, // The icon stays.
    );
    return () => {
      current = false;
    };
  }, [id, wanted]);
  return (
    <span className="grid size-9 shrink-0 place-items-center overflow-hidden rounded-md bg-raised text-muted">
      {image ? (
        <img src={image} alt="" className="size-full object-cover" />
      ) : (
        <FileSymbol name={name} />
      )}
    </span>
  );
}
