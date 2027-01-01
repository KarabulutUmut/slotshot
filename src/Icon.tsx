const paths = {
  capture:
    "M5 2H3a1 1 0 0 0-1 1v2m9-3h2a1 1 0 0 1 1 1v2M2 11v2a1 1 0 0 0 1 1h2m9-3v2a1 1 0 0 1-1 1h-2M5 8h6M8 5v6",
  save: "M8 2v8m-3.5-3.5L8 10l3.5-3.5M2.5 10v3a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1v-3",
  clear: "M2 4h12M6 4V2h4v2M3.5 4l1 10h7l1-10M6.5 6.5v5m3-5v5",
  settings:
    "M6.6 1.4h2.8l.5 1.7 1.4.8 1.8-.4 1.4 2.4-1.3 1.3v1.6l1.3 1.3-1.4 2.4-1.8-.4-1.4.8-.5 1.7H6.6l-.5-1.7-1.4-.8-1.8.4-1.4-2.4 1.3-1.3V7.2L1.5 5.9l1.4-2.4 1.8.4 1.4-.8zM10.4 8a2.4 2.4 0 1 1-4.8 0 2.4 2.4 0 1 1 4.8 0",
  hand: "M5 8V4a1 1 0 0 1 2 0v3M7 5V2.8a1 1 0 0 1 2 0V7m0-3a1 1 0 0 1 2 0v4m0-2.5a1 1 0 0 1 2 0v4a4.5 4.5 0 0 1-4.5 4.6C6 14.1 5 13 4 11.6l-2-3a1 1 0 0 1 1.5-1.3L5 9V7",
  plus: "M8 3v10M3 8h10",
  minus: "M3 8h10",
  check: "m3.3 8.3 3 3 6.5-6.5",
  replace:
    "M14 2v4h-4M2 14v-4h4M2.6 6a5.8 5.8 0 0 1 10-1.7L14 6M2 10l1.4 1.7a5.8 5.8 0 0 0 10-1.7",
  folder:
    "M1.5 12V4a1 1 0 0 1 1-1H6l1.6 2h5.9a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1Zm0-5h13",
  info: "M14.4 8A6.4 6.4 0 1 1 1.6 8a6.4 6.4 0 1 1 12.8 0ZM8 7v4M8 4.7v.2",
  warning:
    "M7 2.6a1.15 1.15 0 0 1 2 0l5.5 9.5a1.15 1.15 0 0 1-1 1.7h-11a1.15 1.15 0 0 1-1-1.7L7 2.6ZM8 6v3.2m0 2.1v.1",
};

export default function Icon({ name }: { name: keyof typeof paths }) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.2"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={paths[name]} />
    </svg>
  );
}
