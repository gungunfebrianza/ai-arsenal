import React from "react";

interface BrandIconProps {
  size?: number;
  className?: string;
}

/** Google Flow — cinematic flowing wave ribbon + play prism */
export const GoogleFlowIcon: React.FC<BrandIconProps> = ({
  size = 14,
  className,
}) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    className={className}
    aria-hidden="true"
  >
    <path
      d="M4 16.5C5.6 11.2 9.2 7.5 14 7.5H20"
      stroke="currentColor"
      strokeWidth="2.3"
      strokeLinecap="round"
    />
    <path
      d="M4 12.2C6.8 12.2 8.4 15.8 12.5 16.5C15.8 17 18.2 14.8 20 12.5"
      stroke="currentColor"
      strokeWidth="2.2"
      strokeLinecap="round"
      opacity="0.72"
    />
    <circle cx="19" cy="7.5" r="2.2" fill="currentColor" />
  </svg>
);

/** Higgsfield AI — stylized kinetic H-field & cinema orbital rings */
export const HiggsfieldIcon: React.FC<BrandIconProps> = ({
  size = 14,
  className,
}) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    className={className}
    aria-hidden="true"
  >
    <rect
      x="3"
      y="3"
      width="18"
      height="18"
      rx="5"
      stroke="currentColor"
      strokeWidth="1.9"
      opacity="0.55"
    />
    <path
      d="M8 7.5V16.5M16 7.5V16.5M8 12H16"
      stroke="currentColor"
      strokeWidth="2.4"
      strokeLinecap="round"
    />
    <circle cx="12" cy="12" r="2" fill="currentColor" />
  </svg>
);

/** Anthropic / Claude — radial starburst mark */
export const ClaudeBrandIcon: React.FC<BrandIconProps> = ({
  size = 14,
  className,
}) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    className={className}
    aria-hidden="true"
  >
    <path
      d="M12 2.5V8.5M12 15.5V21.5M2.5 12H8.5M15.5 12H21.5M5.3 5.3L9.5 9.5M14.5 14.5L18.7 18.7M18.7 5.3L14.5 9.5M9.5 14.5L5.3 18.7"
      stroke="currentColor"
      strokeWidth="2.1"
      strokeLinecap="round"
    />
    <circle cx="12" cy="12" r="2.2" fill="currentColor" />
  </svg>
);

/** OpenAI — geometric hexagonal bloom knot */
export const OpenAIBrandIcon: React.FC<BrandIconProps> = ({
  size = 14,
  className,
}) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    className={className}
    aria-hidden="true"
  >
    <path
      d="M12 3.2L18.8 7.1V15L12 18.9L5.2 15V7.1L12 3.2Z"
      stroke="currentColor"
      strokeWidth="1.85"
      strokeLinejoin="round"
    />
    <path
      d="M12 3.2V11.1M18.8 7.1L12 11.1M18.8 15L12 11.1M12 18.9V11.1M5.2 15L12 11.1M5.2 7.1L12 11.1"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      opacity="0.78"
    />
    <circle cx="12" cy="11.1" r="2.2" fill="currentColor" />
  </svg>
);

/** DeepSeek — sleek geometric whale / sonar crest */
export const DeepSeekBrandIcon: React.FC<BrandIconProps> = ({
  size = 14,
  className,
}) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    className={className}
    aria-hidden="true"
  >
    <path
      d="M3.5 14.2C5.2 9.4 9.5 6.8 14.6 7.3C17.8 7.6 19.8 9.6 20.5 12.2C18.6 11.7 16.9 12.4 16 14C14.8 16.1 12.4 17.5 9.2 17.5C6.5 17.5 4.4 16.2 3.5 14.2Z"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinejoin="round"
    />
    <circle cx="12.8" cy="11.2" r="1.35" fill="currentColor" />
    <path
      d="M17.5 6.5C18.5 5.2 19.8 4.8 21 5"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
    />
  </svg>
);

/** Google Gemini — iconic 4-point concave star */
export const GeminiBrandIcon: React.FC<BrandIconProps> = ({
  size = 14,
  className,
}) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="currentColor"
    className={className}
    aria-hidden="true"
  >
    <path d="M12 2C12.8 7.4 16.6 11.2 22 12C16.6 12.8 12.8 16.6 12 22C11.2 16.6 7.4 12.8 2 12C7.4 11.2 11.2 7.4 12 2Z" />
  </svg>
);

/** Cursor — crisp 3D faceted cursor cube */
export const CursorBrandIcon: React.FC<BrandIconProps> = ({
  size = 14,
  className,
}) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    className={className}
    aria-hidden="true"
  >
    <path
      d="M5 4L19.5 10.6L12.7 13.1L10.2 19.8L5 4Z"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinejoin="round"
    />
    <path
      d="M12.7 13.1L18.5 18.8"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
    />
  </svg>
);

/** OpenRouter — branching multi-model routing paths */
export const OpenRouterBrandIcon: React.FC<BrandIconProps> = ({
  size = 14,
  className,
}) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    className={className}
    aria-hidden="true"
  >
    <circle cx="5.5" cy="12" r="2.3" fill="currentColor" />
    <circle cx="18.5" cy="6.5" r="2.1" fill="currentColor" />
    <circle cx="18.5" cy="17.5" r="2.1" fill="currentColor" />
    <path
      d="M7.8 12H11.2C13 12 13.5 6.5 16.4 6.5M11.2 12C13 12 13.5 17.5 16.4 17.5"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
    />
  </svg>
);

/** Midjourney — minimalist geometric twin sails */
export const MidjourneyBrandIcon: React.FC<BrandIconProps> = ({
  size = 14,
  className,
}) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    className={className}
    aria-hidden="true"
  >
    <path
      d="M5 17.5H19M7 15.5C9 12.2 10 8.5 10.4 5C12.8 7.8 13.8 11.4 14 15.5M14.5 15.5C15.8 12.8 16.4 10.2 16.6 7.8C18 9.8 18.8 12.4 18.8 15.5"
      stroke="currentColor"
      strokeWidth="1.9"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

/** Perplexity — crisp geometric prism compass */
export const PerplexityBrandIcon: React.FC<BrandIconProps> = ({
  size = 14,
  className,
}) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    className={className}
    aria-hidden="true"
  >
    <path
      d="M12 3V21M5.5 6.5L12 12L18.5 6.5M5.5 17.5L12 12L18.5 17.5M5.5 6.5V17.5M18.5 6.5V17.5"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);
