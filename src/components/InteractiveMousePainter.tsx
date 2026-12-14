import { memo } from 'react';
import type { ClickButton } from '../core/types';

interface InteractiveMousePainterProps {
  selectedButton: ClickButton;
  onSelectButton: (button: ClickButton) => void;
}

export const InteractiveMousePainter = memo(function InteractiveMousePainter({
  selectedButton,
  onSelectButton,
}: InteractiveMousePainterProps) {
  const isLeft = selectedButton === 'left';
  const isMiddle = selectedButton === 'middle';
  const isRight = selectedButton === 'right';
  const isX1 = selectedButton === 'x1';
  const isX2 = selectedButton === 'x2';

  return (
    <div className="flex items-center justify-center">
      <svg
        viewBox="0 0 180 230"
        className="h-48 w-40 select-none"
        role="group"
        aria-label="Interactive mouse button diagram"
      >
        <rect
          x="26"
          y="12"
          width="128"
          height="206"
          rx="58"
          fill="#09090b"
          stroke="#27272a"
          strokeWidth="2"
        />

        <path
          d="M 27 98 Q 90 106 153 98"
          fill="none"
          stroke="#27272a"
          strokeWidth="1.5"
        />

        {/* Left Click Button */}
        <g
          role="button"
          tabIndex={0}
          aria-label="Select Left Mouse Button"
          aria-pressed={isLeft}
          onClick={() => onSelectButton('left')}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              onSelectButton('left');
            }
          }}
          className="cursor-pointer focus:outline-none"
        >
          <path
            d="M 32 68 C 32 32, 52 18, 86 17 L 86 92 Q 56 96 32 91 Z"
            fill={isLeft ? '#06b6d4' : '#141418'}
            stroke={isLeft ? '#67e8f9' : '#3f3f46'}
            strokeWidth="1.75"
          />
          <text
            x="57"
            y="62"
            textAnchor="middle"
            fill={isLeft ? '#09090b' : '#a1a1aa'}
            fontSize="11"
            fontFamily="JetBrains Mono, monospace"
            fontWeight="700"
          >
            L
          </text>
        </g>

        {/* Right Click Button */}
        <g
          role="button"
          tabIndex={0}
          aria-label="Select Right Mouse Button"
          aria-pressed={isRight}
          onClick={() => onSelectButton('right')}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              onSelectButton('right');
            }
          }}
          className="cursor-pointer focus:outline-none"
        >
          <path
            d="M 94 17 C 128 18, 148 32, 148 68 L 148 91 Q 124 96 94 92 Z"
            fill={isRight ? '#06b6d4' : '#141418'}
            stroke={isRight ? '#67e8f9' : '#3f3f46'}
            strokeWidth="1.75"
          />
          <text
            x="123"
            y="62"
            textAnchor="middle"
            fill={isRight ? '#09090b' : '#a1a1aa'}
            fontSize="11"
            fontFamily="JetBrains Mono, monospace"
            fontWeight="700"
          >
            R
          </text>
        </g>

        {/* Middle Scroll Wheel Button */}
        <g
          role="button"
          tabIndex={0}
          aria-label="Select Middle Mouse Button"
          aria-pressed={isMiddle}
          onClick={() => onSelectButton('middle')}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              onSelectButton('middle');
            }
          }}
          className="cursor-pointer focus:outline-none"
        >
          <rect
            x="81"
            y="30"
            width="18"
            height="46"
            rx="8"
            fill={isMiddle ? '#06b6d4' : '#18181b'}
            stroke={isMiddle ? '#67e8f9' : '#52525b'}
            strokeWidth="1.75"
          />
          <line
            x1="90"
            y1="38"
            x2="90"
            y2="68"
            stroke={isMiddle ? '#09090b' : '#52525b'}
            strokeWidth="1.5"
            strokeDasharray="3 3"
          />
        </g>

        {/* Side Button X2 */}
        <g
          role="button"
          tabIndex={0}
          aria-label="Select Side Button X2"
          aria-pressed={isX2}
          onClick={() => onSelectButton('x2')}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              onSelectButton('x2');
            }
          }}
          className="cursor-pointer focus:outline-none"
        >
          <rect
            x="14"
            y="104"
            width="12"
            height="28"
            rx="4"
            fill={isX2 ? '#06b6d4' : '#18181b'}
            stroke={isX2 ? '#67e8f9' : '#3f3f46'}
            strokeWidth="1.5"
          />
        </g>

        {/* Side Button X1 */}
        <g
          role="button"
          tabIndex={0}
          aria-label="Select Side Button X1"
          aria-pressed={isX1}
          onClick={() => onSelectButton('x1')}
          onKeyDown={(e) => {
            if (e.key === 'Enter' || e.key === ' ') {
              e.preventDefault();
              onSelectButton('x1');
            }
          }}
          className="cursor-pointer focus:outline-none"
        >
          <rect
            x="14"
            y="138"
            width="12"
            height="28"
            rx="4"
            fill={isX1 ? '#06b6d4' : '#18181b'}
            stroke={isX1 ? '#67e8f9' : '#3f3f46'}
            strokeWidth="1.5"
          />
        </g>

        <text
          x="90"
          y="168"
          textAnchor="middle"
          fill="#67e8f9"
          fontSize="10"
          fontFamily="JetBrains Mono, monospace"
        >
          {selectedButton.toUpperCase()}
        </text>
      </svg>
    </div>
  );
});
