import { useState } from "react";
import Icon from "./Icon";
import ShortcutSettings from "./ShortcutSettings";

type Props = {
  directory: string | null;
  pictures: string | null;
  count: number;
  mac: boolean;
  ready: boolean;
  error?: string;
  configure: (useDefault: boolean) => void;
  resize: (count: number) => void;
};

export default function Settings({
  directory,
  pictures,
  count,
  mac,
  ready,
  error,
  configure,
  resize,
}: Props) {
  const [expanded, setExpanded] = useState(false);
  const name = directory?.split(mac ? "/" : /[\\/]/).pop() || directory;
  return (
    <>
      {!directory && (
        <div className="setup">
          <p>
            Choose a folder for saved PNGs. You can change it later in Settings.
          </p>
          <p className="path">
            {pictures ?? "Pictures is unavailable. Choose another folder."}
          </p>
          <div className="dialog-actions">
            <button
              className="secondary"
              disabled={!ready}
              onClick={() => configure(false)}
            >
              Choose Folder…
            </button>
            <button
              className="primary"
              disabled={!ready || !pictures}
              onClick={() => configure(true)}
            >
              Use Pictures
            </button>
          </div>
        </div>
      )}
      <div className="preference-group">
        {directory && (
          <div className="preference folder-row">
            <span>Export folder</span>
            <button
              className="folder"
              title={directory}
              aria-label={`Show full path for ${directory}`}
              aria-expanded={expanded}
              onClick={() => setExpanded(!expanded)}
            >
              <Icon name="folder" />
              <bdi>{name}</bdi>
            </button>
            <button
              className="secondary"
              disabled={!ready}
              onClick={() => configure(false)}
            >
              Change…
            </button>
            {expanded && <bdi className="path">{directory}</bdi>}
          </div>
        )}
        <div className="preference">
          <span>Slots</span>
          <div className="stepper" role="group" aria-label="Number of slots">
            <button
              aria-label="Remove a slot"
              disabled={!ready || count <= 1}
              onClick={() => resize(count - 1)}
            >
              <Icon name="minus" />
            </button>
            <output aria-label="Slot count">{count}</output>
            <button
              aria-label="Add a slot"
              disabled={!ready || count >= 10}
              onClick={() => resize(count + 1)}
            >
              <Icon name="plus" />
            </button>
          </div>
        </div>
      </div>
      <p className="note">Slots stay local. Exports are separate PNG files.</p>
      {error && (
        <p role="alert" className="warning">
          {error}
        </p>
      )}
      {directory && <ShortcutSettings mac={mac} disabled={!ready} />}
    </>
  );
}
