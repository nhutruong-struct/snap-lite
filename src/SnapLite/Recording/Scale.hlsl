// Draws one picture over the whole of another. The compiled code is in ScaleShaders.cs; after a change here run
//   python tools/compile-shaders.py

Texture2D picture : register(t0);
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
