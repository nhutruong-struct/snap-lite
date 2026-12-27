// Draws one picture over another, and the mouse pointer. The compiled code is in the .bin files here; after a change here run
//   python tools/compile-shaders.py

Texture2D picture : register(t0);
Texture2D onBlack : register(t1);
Texture2D onWhite : register(t2);
SamplerState pixels : register(s0);

struct Corner
{
    float4 position : SV_Position;
    float2 at : TEXCOORD0;
};

// One triangle that covers the target, made from the vertex number: no vertex buffer is needed.
Corner Vertex(uint id : SV_VertexID)
{
    Corner c;
    c.at = float2((id << 1) & 2, id & 2);
    c.position = float4(c.at * float2(2, -2) + float2(-1, 1), 0, 1);
    return c;
}

float4 Pixel(Corner c) : SV_Target
{
    return picture.Sample(pixels, c.at);
}

// The pointer over the picture under it. How it looks on black and on white tells all there is to know: what it adds
// and how much it lets through, less than nothing where it inverts, as the text cursor does.
float4 Pointer(Corner c) : SV_Target
{
    float3 black = onBlack.Sample(pixels, c.at).rgb, white = onWhite.Sample(pixels, c.at).rgb;
    return float4(black + picture.Load(int3(c.position.xy, 0)).rgb * (white - black), 1);
}
