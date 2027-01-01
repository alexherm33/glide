/** A folded paper airplane. */
export function Logo({ size = 18 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="8 9 48 48"
      fill="var(--brand, #528bff)"
      aria-hidden="true"
    >
      <path d="M53 11 9.5 28.5 27 36.5Z" />
      <path d="M53 11 27 36.5 35.5 54.5Z" fillOpacity=".62" />
    </svg>
  );
}
