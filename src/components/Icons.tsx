type IconProps = { size?: number; className?: string };

const solid = (path: React.ReactNode) =>
  function SolidIcon({ size = 22, className }: IconProps) {
    return (
      <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" className={className} aria-hidden="true">
        {path}
      </svg>
    );
  };

export const HomeIcon = solid(
  <path d="M10.7 2.9a2 2 0 0 1 2.6 0l7.6 6.5c.9.8.4 2.2-.8 2.2h-.3v7.6a2 2 0 0 1-2 2H6.2a2 2 0 0 1-2-2v-7.6h-.3c-1.2 0-1.7-1.4-.8-2.2l7.6-6.5Z" />,
);
export const SearchIcon = solid(
  <>
    <circle cx="10.5" cy="10.5" r="8" />
    <path d="m16 16 4.6 4.6" stroke="currentColor" strokeWidth="3" strokeLinecap="round" />
  </>,
);
export const LibraryIcon = solid(
  <>
    <path d="M4.5 7.2a2 2 0 0 1 2-2h6.6a2 2 0 0 1 2 2v13c0 .9-1 1.3-1.7.8l-3.6-2.9-3.6 2.9c-.7.5-1.7.1-1.7-.8v-13Z" />
    <path d="M9 2.8h7.5a3 3 0 0 1 3 3v11.4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
  </>,
);
export const GearIcon = solid(
  <path
    fillRule="evenodd"
    d="M10 2.8a1 1 0 0 1 1-.8h2a1 1 0 0 1 1 .8l.4 2 1.7 1 2-.7a1 1 0 0 1 1.2.5l1 1.7a1 1 0 0 1-.2 1.3L18.600 10v4l1.500 1.400a1 1 0 0 1 .2 1.300l-1 1.700a1 1 0 0 1-1.200.5l-2-.7-1.700 1-.4 2a1 1 0 0 1-1 .8h-2a1 1 0 0 1-1-.8l-.4-2-1.700-1-2 .7a1 1 0 0 1-1.200-.5l-1-1.700a1 1 0 0 1 .2-1.300L5.400 14v-4L3.900 8.600a1 1 0 0 1-.2-1.300l1-1.700a1 1 0 0 1 1.200-.5l2 .7 1.700-1 .4-2ZM12 15.200a3.200 3.200 0 1 0 0-6.400 3.200 3.200 0 0 0 0 6.400Z"
  />,
);

const MARK_BODY =
  "M4 0H11A4 4 0 0 1 15 4V19.6C15 21.5 17.3 22.4 18.6 21L37.4 1.3A4 4 0 0 1 40.3 0H41A4 4 0 0 1 45 4V8.5A4 4 0 0 1 43.9 11.3L23.4 33.6A4.5 4.5 0 0 1 20.1 35H4A4 4 0 0 1 0 31V4A4 4 0 0 1 4 0Z";
const MARK_DOT = "M32 28.5A6.5 6.5 0 1 1 45 28.5A6.5 6.5 0 1 1 32 28.5Z";

/** The whole logo as one path, in a 45 x 35 box. */
export const MARK_PATH = `${MARK_BODY} ${MARK_DOT}`;

/** Vira logo. `size` is the width. */
export function ViraMark({ size = 32, className, style }: IconProps & { style?: React.CSSProperties }) {
  return (
    <svg width={size} height={(size * 35) / 45} viewBox="0 0 45 35" fill="currentColor" className={className} style={style} aria-hidden="true">
      <path d={MARK_PATH} />
    </svg>
  );
}

export const SpotifyIcon = ({ size = 15 }: { size?: number | string }) => (
  <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
    <path d="M12 1.5a10.5 10.5 0 1 0 0 21 10.5 10.5 0 0 0 0-21Zm4.8 15.2a.7.7 0 0 1-1 .2c-2.6-1.6-5.9-2-9.8-1.1a.7.7 0 1 1-.3-1.4c4.3-1 7.9-.5 10.8 1.3.3.2.4.7.3 1Zm1.3-3a.9.9 0 0 1-1.2.3c-3-1.8-7.5-2.4-11-1.3a.9.9 0 1 1-.5-1.7c4-1.2 9-.6 12.4 1.5.4.2.5.8.3 1.2Zm.1-3.1C14.6 8.5 8.7 8.3 5.3 9.3a1 1 0 1 1-.6-2c3.9-1.2 10.4-1 14.5 1.5a1 1 0 0 1-1 1.8Z"/>
  </svg>
);
