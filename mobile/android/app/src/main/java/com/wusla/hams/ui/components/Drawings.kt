package com.wusla.hams.ui.components

/** The pencil drawings of setup and the guide. All 300 × 220 units. */
object Drawings {
    /** A friendly mic in a small garden, with the sun out. */
    val hello = Drawing().apply {
        oval(264f, 32f, 18f, fill = Crayon.Sun)
        for ((x0, y0, x1, y1) in listOf(
            listOf(264f, 8f, 264f, 0f), listOf(281f, 15f, 288f, 8f), listOf(288f, 32f, 298f, 32f),
            listOf(281f, 49f, 288f, 56f), listOf(247f, 15f, 240f, 8f), listOf(240f, 32f, 230f, 32f),
        )) line(x0, y0, x1, y1, ink = Crayon.Sun, weight = 3f)
        curve(14f, 38f, 8f, 18f, 36f, 12f, 44f, 26f, ink = Crayon.Sky)
        curve(44f, 26f, 60f, 10f, 84f, 28f, 68f, 42f, ink = Crayon.Sky)
        line(14f, 38f, 42f, 42f, 68f, 42f, ink = Crayon.Sky)
        shape(6f, 212f, 30f, 184f, 80f, 172f, 140f, 186f, 200f, 176f, 262f, 180f, 294f, 212f, fill = Crayon.Leaf)
        arc(150f, 104f, 52f, 10f, 160f)
        line(150f, 156f, 150f, 184f)
        line(126f, 186f, 176f, 184f)
        box(120f, 42f, 60f, 100f, 30f, fill = Crayon.Green)
        oval(138f, 80f, 3f)
        oval(162f, 80f, 3f)
        curve(136f, 96f, 144f, 108f, 156f, 108f, 164f, 96f)
        oval(130f, 98f, 4f, 3f, fill = Crayon.Rose, ink = Crayon.Rose, weight = 1f)
        oval(171f, 98f, 4f, 3f, fill = Crayon.Rose, ink = Crayon.Rose, weight = 1f)
        arc(150f, 98f, 62f, -28f, 56f, ink = Crayon.Sky)
        arc(150f, 98f, 76f, -24f, 48f, ink = Crayon.Sky)
        arc(150f, 98f, 62f, 152f, 56f, ink = Crayon.Peach)
        arc(150f, 98f, 76f, 156f, 48f, ink = Crayon.Peach)
        line(50f, 176f, 52f, 148f, ink = Crayon.Green)
        oval(52f, 140f, 8f, fill = Crayon.Rose)
        line(244f, 178f, 242f, 156f, ink = Crayon.Green)
        oval(242f, 149f, 7f, fill = Crayon.Peach)
    }

    /** An envelope on its way: signing in by email. */
    val envelope = Drawing().apply {
        box(70f, 66f, 160f, 106f, 12f, fill = Crayon.Sun)
        line(74f, 74f, 150f, 130f, 226f, 74f)
        line(76f, 166f, 126f, 116f)
        line(224f, 166f, 174f, 116f)
        oval(150f, 128f, 17f, fill = Crayon.Rose)
        line(142f, 128f, 148f, 135f, 160f, 121f)
        shape(232f, 34f, 284f, 16f, 262f, 62f, 252f, 46f, fill = Crayon.Sky)
        line(252f, 46f, 284f, 16f)
        curve(226f, 56f, 204f, 62f, 214f, 30f, 188f, 38f, ink = Crayon.Sky)
        line(24f, 100f, 56f, 100f, ink = Crayon.Green)
        line(16f, 122f, 54f, 122f, ink = Crayon.Green)
        line(30f, 144f, 58f, 144f, ink = Crayon.Green)
    }

    /** A keyboard with its switch turned on. */
    val keyboard = Drawing().apply {
        box(34f, 92f, 232f, 108f, 16f, fill = Crayon.Sky)
        for (i in 0..6) box(48f + i * 30f, 106f, 22f, 20f, 5f)
        for (i in 0..5) box(63f + i * 30f, 134f, 22f, 20f, 5f)
        box(48f, 164f, 34f, 22f, 6f)
        box(90f, 164f, 118f, 22f, 8f, fill = Crayon.Green)
        box(216f, 164f, 36f, 22f, 6f)
        box(116f, 36f, 70f, 34f, 17f, fill = Crayon.Green)
        oval(168f, 53f, 12f, fill = Crayon.Sun)
        label("on", 138f, 52f, 22f)
        line(206f, 30f, 218f, 20f, ink = Crayon.Peach, weight = 3f)
        line(212f, 50f, 228f, 50f, ink = Crayon.Peach, weight = 3f)
        line(96f, 30f, 86f, 20f, ink = Crayon.Peach, weight = 3f)
    }

    /** A list of keyboards, with Hams picked. */
    val choose = Drawing().apply {
        box(58f, 20f, 184f, 180f, 18f)
        oval(88f, 56f, 9f)
        line(108f, 57f, 186f, 56f)
        box(68f, 82f, 164f, 46f, 12f, fill = Crayon.Green)
        oval(88f, 105f, 9f, fill = Crayon.Sun)
        oval(88f, 105f, 3f)
        label("Hams", 138f, 104f, 28f)
        oval(88f, 156f, 9f)
        line(108f, 157f, 204f, 155f)
        // A finger tapping the picked row.
        shape(196f, 118f, 206f, 112f, 214f, 118f, 226f, 146f, 242f, 140f, 260f, 150f, 268f, 184f, 252f, 212f, 222f, 212f, 196f, 178f, 208f, 174f, 214f, 180f, fill = Crayon.Peach)
    }

    /** The mic, with a shield beside it: it listens only when held. */
    val mic = Drawing().apply {
        box(96f, 30f, 62f, 104f, 31f, fill = Crayon.Green)
        line(96f, 68f, 114f, 68f)
        line(96f, 88f, 114f, 88f)
        arc(127f, 98f, 52f, 10f, 160f)
        line(127f, 150f, 127f, 184f)
        line(100f, 186f, 156f, 184f)
        shape(196f, 82f, 228f, 70f, 260f, 82f, 256f, 134f, 228f, 160f, 200f, 134f, fill = Crayon.Sky)
        line(212f, 112f, 224f, 126f, 246f, 98f)
        arc(127f, 82f, 56f, 150f, 60f, ink = Crayon.Peach)
        arc(127f, 82f, 70f, 154f, 52f, ink = Crayon.Peach)
    }

    /** A phone and a cloud: speech on the phone or on Hams' server. */
    val speech = Drawing().apply {
        box(36f, 40f, 78f, 150f, 16f, fill = Crayon.Leaf)
        line(62f, 52f, 88f, 52f)
        for ((i, h) in listOf(18f, 36f, 52f, 30f, 16f).withIndex()) {
            line(54f + i * 11f, 114f - h / 2f, 54f + i * 11f, 114f + h / 2f, weight = 3.4f)
        }
        curve(162f, 130f, 150f, 92f, 190f, 84f, 200f, 100f)
        curve(200f, 100f, 206f, 58f, 260f, 62f, 256f, 102f)
        curve(256f, 102f, 288f, 98f, 290f, 136f, 260f, 138f)
        line(162f, 130f, 176f, 138f, 260f, 138f)
        oval(214f, 112f, 26f, 18f, fill = Crayon.Sky, ink = Crayon.Sky, weight = 1f)
        curve(122f, 92f, 140f, 74f, 156f, 76f, 170f, 86f, ink = Crayon.Peach)
        line(160f, 74f, 171f, 87f, 155f, 92f, ink = Crayon.Peach)
        label("here", 76f, 208f, 22f)
        label("or cloud", 220f, 166f, 22f)
    }

    /** A thumb on the button: up locks it, left throws it away. */
    val slides = Drawing().apply {
        oval(170f, 148f, 34f, fill = Crayon.Green)
        box(161f, 130f, 18f, 28f, 9f)
        arc(170f, 148f, 16f, 20f, 140f)
        line(170f, 164f, 170f, 170f)
        // A finger on the button, the rest of the hand below.
        shape(
            181f, 164f, 184f, 157f, 191f, 155f, 197f, 159f, 214f, 182f, 221f, 178f, 228f, 180f, 232f, 186f,
            239f, 183f, 246f, 186f, 249f, 193f, 255f, 194f, 261f, 200f, 264f, 218f, 216f, 218f, 205f, 206f,
            190f, 196f, 188f, 189f, 194f, 186f, 204f, 192f, 196f, 182f,
            fill = Crayon.Peach,
        )
        line(170f, 104f, 170f, 66f, ink = Crayon.Green, weight = 3f)
        line(158f, 80f, 170f, 66f, 182f, 80f, ink = Crayon.Green, weight = 3f)
        arc(170f, 28f, 12f, 180f, 180f)
        line(158f, 28f, 158f, 34f)
        line(182f, 28f, 182f, 34f)
        box(150f, 32f, 40f, 28f, 7f, fill = Crayon.Sun)
        label("slide up: lock", 244f, 76f, 22f)
        line(124f, 148f, 90f, 148f, ink = Crayon.Rose, weight = 3f)
        line(104f, 136f, 90f, 148f, 104f, 160f, ink = Crayon.Rose, weight = 3f)
        shape(34f, 134f, 74f, 134f, 68f, 178f, 40f, 178f, fill = Crayon.Rose)
        line(28f, 133f, 80f, 132f)
        line(44f, 133f, 46f, 124f, 62f, 124f, 64f, 133f)
        line(48f, 144f, 49f, 168f)
        line(60f, 144f, 59f, 168f)
        label("slide left: cancel", 76f, 202f, 22f)
    }

    /** A scribbled note turning into a clean one. */
    val tidy = Drawing().apply {
        shape(20f, 46f, 116f, 30f, 134f, 172f, 38f, 188f, fill = Crayon.Peach)
        label("um…", 58f, 66f, 24f)
        curve(42f, 96f, 62f, 76f, 70f, 118f, 96f, 88f)
        label("uh, like", 80f, 120f, 24f)
        line(50f, 121f, 112f, 115f)
        curve(46f, 154f, 66f, 134f, 92f, 176f, 116f, 144f)
        curve(132f, 96f, 148f, 78f, 164f, 80f, 176f, 94f, ink = Crayon.Green)
        line(163f, 96f, 177f, 95f, 175f, 80f, ink = Crayon.Green)
        box(184f, 38f, 98f, 142f, 8f, fill = Crayon.Leaf)
        line(198f, 66f, 266f, 66f)
        line(198f, 88f, 268f, 88f)
        line(198f, 110f, 252f, 110f)
        oval(236f, 148f, 18f, fill = Crayon.Green)
        line(227f, 148f, 234f, 156f, 247f, 140f)
        line(160f, 28f, 160f, 52f, ink = Crayon.Sun, weight = 3f)
        line(148f, 40f, 172f, 40f, ink = Crayon.Sun, weight = 3f)
        line(150f, 172f, 162f, 184f, ink = Crayon.Sun, weight = 3f)
        line(162f, 172f, 150f, 184f, ink = Crayon.Sun, weight = 3f)
    }

    /** A chart in a notebook, and a glass to find older words. */
    val numbers = Drawing().apply {
        box(36f, 24f, 172f, 174f, 14f)
        for (i in 0..5) arc(36f, 44f + i * 27f, 7f, 90f, 180f)
        line(62f, 164f, 188f, 164f)
        box(68f, 124f, 18f, 40f, 4f, fill = Crayon.Sky)
        box(96f, 96f, 18f, 68f, 4f, fill = Crayon.Sun)
        box(124f, 112f, 18f, 52f, 4f, fill = Crayon.Peach)
        box(152f, 66f, 18f, 98f, 4f, fill = Crayon.Green)
        label("96 words!", 112f, 46f, 26f)
        oval(228f, 134f, 36f, fill = Crayon.Sky)
        arc(228f, 134f, 24f, 190f, 70f)
        line(253f, 160f, 282f, 196f, weight = 7f)
    }

    /** A phone with a chat, a keyboard and a paper plane leaving it. */
    val anywhere = Drawing().apply {
        box(70f, 8f, 124f, 204f, 20f)
        box(84f, 30f, 68f, 24f, 10f, fill = Crayon.Sky)
        box(108f, 64f, 72f, 24f, 10f, fill = Crayon.Leaf)
        box(84f, 98f, 52f, 22f, 10f, fill = Crayon.Sky)
        line(78f, 134f, 186f, 133f)
        oval(132f, 164f, 20f, fill = Crayon.Green)
        box(126f, 153f, 12f, 17f, 6f)
        arc(132f, 164f, 11f, 20f, 140f)
        box(88f, 192f, 88f, 12f, 6f)
        shape(214f, 60f, 286f, 34f, 254f, 100f, 240f, 76f, fill = Crayon.Rose)
        line(240f, 76f, 286f, 34f)
        curve(206f, 108f, 232f, 128f, 222f, 84f, 236f, 90f, ink = Crayon.Rose)
        label("hi!", 40f, 70f, 30f)
        curve(30f, 92f, 40f, 104f, 52f, 102f, 60f, 92f, ink = Crayon.Peach)
    }
}
