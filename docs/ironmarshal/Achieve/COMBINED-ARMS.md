# Combined arms research (2026-12-27)

Logan playtest feedback driving this round: tank production not
aggressive, too little anti-air, a Kirov group rushed the base and
the yard did not relocate although the defense clearly could not
hold, no multi-base expansion, single unit type. In 4v4 the team
effectively relied on the VERA AI.

## Sources consulted

- RA2/YR campaign + multiplayer guides (GameFAQs):
  https://gamefaqs.gamespot.com/pc/924479-ea-games-collection/faqs/29511
  https://Gamefaqs.gamespot.com/pc/919867-the-laptop-collection/faqs/31699
  Points used: Guardian GI deployed answers tanks and aircraft;
  Flak Track is cheap mass-producible AA (industrial plant discount)
  and anti-infantry; pack the MCV when air is about to strike the
  construction yard and AA cannot answer; MCV for an extra base
  after superweapon damage; Boomer answered by Destroyer + Dolphin;
  Floating Disc drains power, bring all AA.
- Chinese YR walkthrough notes:
  https://www.skyibis.com/yxgl/28557.html
  Points used: infantry screen in front, tanks behind; V3 behind
  the screen, do not let infantry slip past to kill the artillery;
  Apocalypse + Flak Track + Rocketeer combined push; find the enemy
  war factory early to defend against Kirov production.
- RA3 combined-arms ("立体化") guides:
  https://www.cnqywh.com/zixunyy/11043.html
  https://www.ryhy.cn/hong-se-jing-3-jing-dian-ji-shi-zhan-lue-you-xi-de-wan-fa-te-se-ban-ben-jie-shao-yu-te-se-xi-tong/
  Points used: single unit type is countered, mixed forces win;
  ground needs AA escort (Bullfrog+Apocalypse, IFV+Mirage analogue);
  air needs anti-air cover (MiG+Kirov, Apollo+Carrier analogue);
  adjust composition ratios in real time from enemy composition;
  expansion/ore control first, second refinery cluster mid-game;
  main + support dual track, support harasses flanks and extends
  vision; land/air/sea three-dimensional attack in the late game.

## Adaptation to IronMarshal bot

1. Production tempo: hoard cap 36 -> 40, local queue counts updated
   while filling so composition picks diversify inside one queue
   fill, tank core first (AA escort never starves main armor).
   Deeper queues (8) and surplus 3000 were ablated on amazon seed1
   and reverted: they starved buildings (spent 54725 vs baseline
   73897).
2. Anti-air: AA vehicle ratio kept at the bench-proven formula
   after stronger ratios fielded 13 AA / ~0 main tanks and lost
   economy; the new AA comes from AA/AT infantry (Flak Trooper /
   Guardian GI / Brute, ~1 per 2 basic infantry) and conditional
   AA defense structures (Flak Cannon / Patriot / Gatling, up to 2,
   only when remembered enemy air >= 4 -- unconditional AA cannons
   in the build order lost the amazon cell).
3. Crisis relocation vs air: enemy air power/count within 45 cells
   is tracked separately; tanks do not count as air defense. An
   air group (>=2, power >=40) stronger than 1.2x the AA arm
   (AA vehicles + AA/ground defense structures + AA infantry)
   triggers early yard pack-up and relocation with escort.
   Ground crisis thresholds lowered (power 60 -> 40, ratio
   1.5x -> 1.2x, expected loss > relocation cost).
4. Expansion: MCV gates money 4000 -> 3000, army 16 -> 14, frame
   > 12000 (an ungated early MCV drained the opening economy in
   bench), up to 3 yards, queue cooldown 4500 -> 2700, expansion
   completion counted per deployed yard so a third base can follow
   the second.
5. Combined arms composition: support arm (V3 / Mirage /
   Magnetron) ~1 per 6 main-line vehicles; Soviet Kirov production
   enabled with lab (cap 3, money 5000) alongside fast air for
   Allies/Yuri; capital ship (Dreadnought / Carrier) as second
   naval slot; army/collect includes support and AA/AT infantry so
   waves, defense and escort actually field the mixed force.
   Status log line `combined veh/veh2/aa/support/inf/inf2/air/naval`
   plus queued counters makes composition auditable in bench.

Guardrails unchanged: Visible-only intel, reserve/occupation caps,
playbook ablations, audit zero, tiers parameter-only.
