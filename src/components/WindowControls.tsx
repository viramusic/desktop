import { Minus, Square, X } from "lucide-react";
import { windowClose, windowMinimize, windowToggleMaximize } from "@/lib/tauri";

const base = "w-9 h-8 inline-flex items-center justify-center rounded-lg text-primary/80 transition-colors";

export default function WindowControls() {
  return (
    <div className="no-drag flex items-center">
      <button aria-label="Minimize" className={`${base} hover:bg-hover`} onClick={() => void windowMinimize()}>
        <Minus size={15} />
      </button>
      <button aria-label="Maximize or restore" className={`${base} hover:bg-hover`} onClick={() => void windowToggleMaximize()}>
        <Square size={12} />
      </button>
      <button aria-label="Close" className={`${base} hover:bg-[#e5484d] hover:text-white`} onClick={() => void windowClose()}>
        <X size={16} />
      </button>
    </div>
  );
}
