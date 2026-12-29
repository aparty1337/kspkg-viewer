<script lang="ts">
  /** The letters as they are written; each shape is uncovered by a line drawn along it. Seconds. */
  const STROKES = [
    {
      id: "k",
      shape:
        "M0 0H82V421H0Z",
      line: "M41-5V426",
      width: 92,
      at: 0,
      lasts: 0.2,
    },
    {
      id: "k-arm",
      shape:
        "M70 251L82 240C133 203 176 168 208 112H290C259 182 227 209 168 249L70 300Z",
      line: "M262 95C220 185 160 230 55 290",
      width: 135,
      at: 0.12,
      lasts: 0.2,
    },
    {
      id: "k-leg-s",
      shape:
        "M70 240H82V350C82 327 90 300 118 300C153 300 199 370 242 398C289 428 339 439 394 439C467 439 541 418 563 340V315C545 262 508 246 455 233C437 228 379 218 379 196C379 173 413 168 430 168C468 168 497 184 526 207L572 153C539 119 478 103 432 103C372 103 296 130 296 201C296 239 320 264 352 280C384 294 471 304 471 335C471 362 426 367 406 367C269 367 249 276 168 249Z",
      line: "M50 300C110 250 160 262 205 312C260 372 310 403 394 403C470 403 520 375 520 330C520 285 480 270 430 258C370 245 337 240 337 198C337 150 380 136 432 136C480 136 520 155 565 195",
      width: 118,
      at: 0.24,
      lasts: 0.6,
    },
    {
      id: "k2",
      shape:
        "M897 0H979V421H897Z",
      line: "M938-5V426",
      width: 92,
      at: 0.3,
      lasts: 0.2,
    },
    {
      id: "k2-arm",
      shape:
        "M967 251L979 240C1053 185 1061 190 1116 112H1203C1183 179 1124 221 1067 252L967 300Z",
      line: "M1175 95C1120 185 1060 230 952 290",
      width: 135,
      at: 0.42,
      lasts: 0.2,
    },
    {
      id: "k2-leg-g",
      shape:
        "M967 240H979V350C978 328 983 300 1011 300C1037 300 1062 340 1077 358C1106 393 1139 424 1188 424C1214 424 1233 415 1255 401C1284 417 1304 425 1338 425C1376 425 1408 407 1433 378H1445V145H1433C1405 121 1377 109 1340 109C1251 109 1179 181 1179 270C1179 313 1191 321 1205 355C1171 353 1148 330 1128 305C1107 278 1100 266 1067 252ZM1428 266A86 88 0 1 0 1256 266A86 88 0 1 0 1428 266Z",
      line: "M948 300C1020 235 1060 290 1105 345C1140 390 1190 395 1250 380C1280 390 1300 391 1338 391C1408 391 1466 335 1466 267C1466 199 1410 143 1342 143C1274 143 1217 199 1217 267C1217 320 1240 360 1300 385",
      width: 118,
      at: 0.54,
      lasts: 0.55,
    },
    {
      id: "g-tail",
      shape:
        "M1434 119H1514V363C1514 492 1459 579 1320 579C1276 579 1221 567 1182 546V477H1237C1264 491 1292 500 1323 500C1402 500 1434 452 1434 378Z",
      line: "M1474 113V363C1474 480 1420 540 1318 540C1270 540 1220 525 1168 502",
      width: 118,
      at: 0.86,
      lasts: 0.35,
    },
  ];
  /**
   * The cut p: its halves slide together along the cut. The hairline that docs/logo.svg has beside
   * the cut is left out, because it is thinner than a pixel here.
   */
  const LEFT =
    "M563 569V267C564 179 646 108 733 108C751 108 764 110 782 115L755 180C748 179 739 177 731 177C679 177 642 217 642 269C642 304 658 326 686 344L661 403L645 391V569Z";
  const RIGHT =
    "M812 128C861 155 894 210 894 267C894 353 820 426 734 426C719 426 704 424 689 418L717 353C721 354 725 354 729 354C778 354 817 315 817 266C817 239 805 212 783 196Z";

  let plays = $state(0);
</script>

<button aria-label="kspkg viewer" tabindex="-1" onclick={() => plays++}>
  {#key plays}
    <svg viewBox="0 0 1514 580" aria-hidden="true">
      {#each STROKES as stroke (stroke.id)}
        <mask id="logo-{stroke.id}" maskUnits="userSpaceOnUse" x="-20" y="-20" width="1560" height="620">
          <path
            d={stroke.line}
            pathLength="1"
            stroke-width={stroke.width}
            style:animation-delay="{stroke.at}s"
            style:animation-duration="{stroke.lasts}s"
          />
        </mask>
        <path mask="url(#logo-{stroke.id})" d={stroke.shape} />
      {/each}
      <path class="left" d={LEFT} />
      <path class="right" d={RIGHT} />
    </svg>
  {/key}
</button>

<style>
  svg {
    display: block;
    height: 24px;
    overflow: visible;
    fill: currentColor;
    fill-rule: evenodd;
  }

  mask path {
    fill: none;
    stroke: #fff;
    stroke-dasharray: 1 1.2;
    animation: draw cubic-bezier(0.45, 0.05, 0.35, 1) backwards;
  }

  .left,
  .right {
    transition:
      transform 0.45s cubic-bezier(0.3, 1.7, 0.5, 1),
      fill 0.25s;
    animation: join 0.55s 0.95s cubic-bezier(0.25, 1.45, 0.45, 1) backwards;
  }

  .left {
    --from: translate(63px, -147px);
  }

  .right {
    --from: translate(-63px, 147px);
  }

  button:hover .left {
    transform: translate(20px, -46px);
  }

  button:hover .right {
    transform: translate(-20px, 46px);
    fill: var(--accent);
  }

  @keyframes draw {
    from {
      stroke-dashoffset: 1.05;
    }
  }

  @keyframes join {
    from {
      transform: var(--from);
      opacity: 0;
    }
    45% {
      opacity: 1;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    path {
      animation: none !important;
      transition: none !important;
    }
  }
</style>
